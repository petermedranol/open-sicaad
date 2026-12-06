//! Acciones de escritura sobre usuarios: UNA función por acción, cada una en UNA transacción.
//!
//! Patrón de todas (regla 10): `set_timeouts` -> bloquear actor y objetivo con `FOR UPDATE` y revalidar
//! actor, alcance y jerarquía (`accounts::prepare`) -> validar y aplicar -> auditar (misma transacción) ->
//! encolar el correo (el job se despacha al COMMIT). Devuelven `Ok(Err(Failure))` para los fallos esperados
//! (los handlers los traducen a HTTP en un solo lugar) y `Err` solo para fallos inesperados.

use laravel::db;
use serde_json::{Value, json};

use super::{Failure, MENU, input, invitation};
use crate::audit::{self, Record};
use crate::auth::access::{Campuses, Institutions, Scope};
use crate::auth::accounts::{self, Actor, Outcome, Prepared, TargetState};
use crate::auth::{sessions, users};
use crate::jobs::{SendInvitation, SendPasswordReset};

type Done<T> = laravel::Result<Result<T, Failure>>;

const EMAIL_TAKEN: &str = "El correo ya está registrado.";

fn denied<T>(outcome: Outcome) -> Done<T> {
    Ok(Err(Failure::Access(outcome)))
}

/// Traduce los errores esperados de una transacción: tiempo de bloqueo agotado (503) y correo duplicado por
/// una carrera con otra escritura (el índice único parcial lo impide).
fn guard<T>(result: Done<T>) -> Done<T> {
    match result {
        Err(error) if accounts::is_timeout(&error.to_string()) => denied(Outcome::Busy),
        Err(error) if error.to_string().contains("users_email_lower_unique") => {
            Ok(Err(Failure::invalid("email", EMAIL_TAKEN)))
        }
        other => other,
    }
}

fn snapshot(name: &str, email: &str, institution_id: i64, campus_id: Option<i64>, is_active: bool) -> Value {
    json!({ "name": name, "email": email, "institution_id": institution_id,
            "campus_id": campus_id, "is_active": is_active })
}

/// Un plantel destino válido para el actor: obligatorio salvo para quien ve todos los planteles (`null` =
/// toda la institución); debe existir en la institución y estar en el alcance (404 si no).
async fn check_destination(scope: &Scope, institution_id: i64, campus_id: Option<i64>) -> Done<()> {
    if campus_id.is_none() && scope.campuses != Campuses::All {
        return Ok(Err(Failure::invalid("campus_id", "El plantel es obligatorio.")));
    }
    let institution_exists = db::query!("SELECT 1 FROM institutions WHERE id = {institution_id}")
        .select_one()
        .await?
        .is_some();
    let campus_ok = match campus_id {
        Some(campus) => db::query!("SELECT 1 FROM campuses WHERE id = {campus} AND institution_id = {institution_id}")
            .select_one()
            .await?
            .is_some(),
        None => true,
    };
    if !institution_exists || !campus_ok || !scope.allows(institution_id, campus_id) {
        return denied(Outcome::NotFound);
    }
    Ok(Ok(()))
}

async fn email_taken(email: &str, except: i64) -> laravel::Result<bool> {
    Ok(
        db::query!("SELECT 1 FROM users WHERE lower(email) = {email} AND deleted_at IS NULL AND id <> {except}")
            .select_one()
            .await?
            .is_some(),
    )
}

/// Cierra todas las sesiones y desafíos 2FA y sube `auth_version`. Devuelve cuántas sesiones había.
async fn close_sessions(user_id: i64) -> laravel::Result<u64> {
    users::bump_auth_version(user_id).await?;
    let count = sessions::destroy_all(user_id).await?;
    sessions::delete_challenges_for(user_id).await?;
    Ok(count)
}

// ---------------------------------------------------------------------------------------------------------
// Crear
// ---------------------------------------------------------------------------------------------------------

/// Regla 4: crea al usuario sin contraseña, con `invited_at = now`, y encola la invitación. Devuelve su id.
pub async fn create(actor: Actor<'_>, raw: &input::Raw) -> Done<i64> {
    guard(
        db::transaction(async |_| -> Done<i64> {
            accounts::set_timeouts().await?;
            let context = match accounts::prepare_actor(actor).await? {
                Ok(context) => context,
                Err(outcome) => return denied(outcome),
            };
            if !context.allows(MENU, "operator") {
                return denied(Outcome::Forbidden);
            }
            let scope = context.scope(MENU);
            let (name, email) = match input::validate(raw, true) {
                Ok((Some(name), Some(email))) => (name, email),
                Ok(_) => return Ok(Err(Failure::invalid("name", "Faltan datos."))),
                Err(errors) => return Ok(Err(Failure::Invalid(errors))),
            };
            // La institución solo la elige un platform_admin; los demás crean en la suya.
            let institution_id = match (raw.institution, scope.institutions) {
                (Some(id), Institutions::All) => id,
                (Some(_), _) => {
                    return Ok(Err(Failure::invalid(
                        "institution_id",
                        "Solo un administrador de plataforma elige la institución.",
                    )));
                }
                (None, _) => match context.institution_id {
                    Some(id) => id,
                    None => return denied(Outcome::Forbidden),
                },
            };
            let campus_id = raw.campus.flatten();
            if let Err(failure) = check_destination(&scope, institution_id, campus_id).await? {
                return Ok(Err(failure));
            }
            let now = laravel::now().timestamp();
            let id = db::query!(
                "INSERT INTO users (institution_id, campus_id, name, email, invited_at, created_at, updated_at) \
                 VALUES ({institution_id}, {campus_id}, {name}, {email}, {now}, {now}, {now}) \
                 ON CONFLICT (lower(email)) WHERE deleted_at IS NULL DO NOTHING RETURNING id"
            )
            .scalar::<i64>()
            .await?;
            let Some(id) = id else {
                return Ok(Err(Failure::invalid("email", EMAIL_TAKEN)));
            };
            let after = snapshot(&name, &email, institution_id, campus_id, true);
            audit::record(Record {
                actor: Some(actor.id),
                entity_type: "user",
                entity_id: id,
                action: "created",
                before: &Value::Null,
                after: &after,
                fields: &["name", "email", "institution_id", "campus_id", "is_active"],
                meta: Value::Null,
                ip: actor.ip,
            })
            .await?;
            queue_invitation(actor, id, &after).await?;
            Ok(Ok(id))
        })
        .await,
    )
}

/// Audita y encola la invitación (el job se despacha al COMMIT, dentro de la transacción).
async fn queue_invitation(actor: Actor<'_>, user_id: i64, state: &Value) -> laravel::Result<()> {
    audit::record(Record {
        actor: Some(actor.id),
        entity_type: "user",
        entity_id: user_id,
        action: "invitation_sent",
        before: state,
        after: state,
        fields: &[],
        meta: Value::Null,
        ip: actor.ip,
    })
    .await?;
    SendInvitation { user_id }.dispatch().await?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// Editar
// ---------------------------------------------------------------------------------------------------------

/// Regla 5: `operator` solo el nombre; `administrator`+ también correo y plantel (cierran sesiones; un correo
/// nuevo con invitación pendiente reenvía la invitación al correo nuevo e invalida la anterior).
pub async fn update(actor: Actor<'_>, target_id: i64, raw: &input::Raw) -> Done<()> {
    guard(
        db::transaction(async |_| -> Done<()> {
            accounts::set_timeouts().await?;
            let Prepared { context, row } =
                match accounts::prepare(actor, target_id, TargetState::Live, MENU, "operator", false).await? {
                    Ok(prepared) => prepared,
                    Err(outcome) => return denied(outcome),
                };
            let (name, email) = match input::validate(raw, false) {
                Ok(valid) => valid,
                Err(errors) => return Ok(Err(Failure::Invalid(errors))),
            };
            let email_changed = email.as_ref().is_some_and(|email| *email != row.email.to_lowercase());
            let campus_changed = raw.campus.is_some_and(|campus| campus != row.campus_id);
            if email_changed || campus_changed {
                if !context.allows(MENU, "administrator") {
                    return denied(Outcome::Forbidden);
                }
                // Quien cambiara su propio correo o plantel se cerraría la sesión / se trasladaría a sí mismo.
                if actor.id == target_id {
                    return denied(Outcome::SelfAction);
                }
            }
            let new_name = name.unwrap_or_else(|| row.name.clone());
            let new_email = email.unwrap_or_else(|| row.email.clone());
            let new_campus = raw.campus.unwrap_or(row.campus_id);
            if email_changed && email_taken(&new_email, target_id).await? {
                return Ok(Err(Failure::invalid("email", EMAIL_TAKEN)));
            }
            if campus_changed {
                let scope = context.scope(MENU);
                if let Err(failure) = check_destination(&scope, row.institution_id, new_campus).await? {
                    return Ok(Err(failure));
                }
            }
            let pending = invitation::is_pending(target_id).await?;
            let now = laravel::now().timestamp();
            db::query!(
                "UPDATE users SET name = {new_name}, email = {new_email}, campus_id = {new_campus}, updated_at = {now} \
                 WHERE id = {target_id}"
            )
            .update()
            .await?;
            // `updated` guarda el plantel de origen: el traslado se audita aparte (`transferred`).
            let before = snapshot(&row.name, &row.email, row.institution_id, row.campus_id, row.is_active);
            let renamed = snapshot(&new_name, &new_email, row.institution_id, row.campus_id, row.is_active);
            audit::record(Record {
                actor: Some(actor.id),
                entity_type: "user",
                entity_id: target_id,
                action: "updated",
                before: &before,
                after: &renamed,
                fields: &["name", "email"],
                meta: Value::Null,
                ip: actor.ip,
            })
            .await?;
            if campus_changed {
                let moved = snapshot(&new_name, &new_email, row.institution_id, new_campus, row.is_active);
                audit::record(Record {
                    actor: Some(actor.id),
                    entity_type: "user",
                    entity_id: target_id,
                    action: "transferred",
                    before: &before,
                    after: &moved,
                    fields: &["institution_id", "campus_id"],
                    meta: Value::Null,
                    ip: actor.ip,
                })
                .await?;
            }
            if email_changed || campus_changed {
                close_sessions(target_id).await?;
            }
            if email_changed {
                // Todo token del correo anterior deja de servir; con invitación pendiente se reenvía al nuevo.
                invitation::revoke_tokens(&row.email).await?;
                if pending && row.is_active {
                    let now_state = snapshot(&new_name, &new_email, row.institution_id, new_campus, row.is_active);
                    queue_invitation(actor, target_id, &now_state).await?;
                }
            }
            Ok(Ok(()))
        })
        .await,
    )
}

// ---------------------------------------------------------------------------------------------------------
// Ciclo de vida: desactivar, reactivar, eliminar, restaurar (las tres primeras delegan en `accounts`)
// ---------------------------------------------------------------------------------------------------------

fn outcome(outcome: Outcome) -> Done<()> {
    match outcome {
        Outcome::Done => Ok(Ok(())),
        other => denied(other),
    }
}

pub async fn set_active(actor: Actor<'_>, target_id: i64, active: bool) -> Done<()> {
    outcome(accounts::set_active(actor, target_id, active).await?)
}

pub async fn delete(actor: Actor<'_>, target_id: i64) -> Done<()> {
    outcome(accounts::soft_delete(actor, target_id).await?)
}

/// Restaura a un eliminado (`super_admin`): queda DESACTIVADO. 409 si su correo ya lo usa otro usuario.
pub async fn restore(actor: Actor<'_>, target_id: i64) -> Done<()> {
    guard(
        db::transaction(async |_| -> Done<()> {
            accounts::set_timeouts().await?;
            let Prepared { row, .. } =
                match accounts::prepare(actor, target_id, TargetState::Deleted, MENU, "super_admin", true).await? {
                    Ok(prepared) => prepared,
                    Err(outcome) => return denied(outcome),
                };
            if email_taken(&row.email.to_lowercase(), target_id).await? {
                return Ok(Err(Failure::Conflict("email_taken")));
            }
            let now = laravel::now().timestamp();
            db::query!(
                "UPDATE users SET deleted_at = NULL, is_active = false, updated_at = {now} WHERE id = {target_id}"
            )
            .update()
            .await?;
            let state = snapshot(&row.name, &row.email, row.institution_id, row.campus_id, false);
            audit::record(Record {
                actor: Some(actor.id),
                entity_type: "user",
                entity_id: target_id,
                action: "restored",
                before: &state,
                after: &state,
                fields: &["is_active"],
                meta: Value::Null,
                ip: actor.ip,
            })
            .await?;
            Ok(Ok(()))
        })
        .await,
    )
}

// ---------------------------------------------------------------------------------------------------------
// Credenciales: invitación, restablecimiento, sesiones
// ---------------------------------------------------------------------------------------------------------

/// Regla 7: solo con la invitación sin aceptar y el usuario activo; invalida los tokens previos.
pub async fn resend_invitation(actor: Actor<'_>, target_id: i64) -> Done<()> {
    guard(
        db::transaction(async |_| -> Done<()> {
            accounts::set_timeouts().await?;
            let Prepared { row, .. } =
                match accounts::prepare(actor, target_id, TargetState::Live, MENU, "administrator", false).await? {
                    Ok(prepared) => prepared,
                    Err(outcome) => return denied(outcome),
                };
            if !row.is_active || !invitation::is_pending(target_id).await? {
                return Ok(Err(Failure::Conflict("invitation_not_pending")));
            }
            invitation::revoke_tokens(&row.email).await?;
            let now = laravel::now().timestamp();
            db::query!("UPDATE users SET invited_at = {now}, updated_at = {now} WHERE id = {target_id}")
                .update()
                .await?;
            let state = snapshot(&row.name, &row.email, row.institution_id, row.campus_id, row.is_active);
            queue_invitation(actor, target_id, &state).await?;
            Ok(Ok(()))
        })
        .await,
    )
}

/// Regla 7: solo si ya aceptó la invitación (y está activo); reutiliza el flujo de reset (`SendPasswordReset`).
pub async fn send_password_reset(actor: Actor<'_>, target_id: i64) -> Done<()> {
    guard(
        db::transaction(async |_| -> Done<()> {
            accounts::set_timeouts().await?;
            let Prepared { row, .. } =
                match accounts::prepare(actor, target_id, TargetState::Live, MENU, "administrator", false).await? {
                    Ok(prepared) => prepared,
                    Err(outcome) => return denied(outcome),
                };
            if invitation::is_pending(target_id).await? {
                return Ok(Err(Failure::Conflict("invitation_pending")));
            }
            if !row.is_active {
                return Ok(Err(Failure::Conflict("user_inactive")));
            }
            let state = snapshot(&row.name, &row.email, row.institution_id, row.campus_id, row.is_active);
            audit::record(Record {
                actor: Some(actor.id),
                entity_type: "user",
                entity_id: target_id,
                action: "password_reset_sent",
                before: &state,
                after: &state,
                fields: &[],
                meta: Value::Null,
                ip: actor.ip,
            })
            .await?;
            SendPasswordReset {
                email: row.email.to_lowercase(),
            }
            .dispatch()
            .await?;
            Ok(Ok(()))
        })
        .await,
    )
}

/// Regla 7: borra todas sus sesiones e incrementa `auth_version` (nadie lo hace sobre sí mismo desde aquí).
pub async fn revoke_sessions(actor: Actor<'_>, target_id: i64) -> Done<()> {
    guard(
        db::transaction(async |_| -> Done<()> {
            accounts::set_timeouts().await?;
            let Prepared { row, .. } =
                match accounts::prepare(actor, target_id, TargetState::Live, MENU, "administrator", true).await? {
                    Ok(prepared) => prepared,
                    Err(outcome) => return denied(outcome),
                };
            let count = i64::try_from(close_sessions(target_id).await?).unwrap_or(i64::MAX);
            let state = snapshot(&row.name, &row.email, row.institution_id, row.campus_id, row.is_active);
            audit::record(Record {
                actor: Some(actor.id),
                entity_type: "user",
                entity_id: target_id,
                action: "sessions_revoked",
                before: &state,
                after: &state,
                fields: &[],
                meta: json!({ "count": count }),
                ip: actor.ip,
            })
            .await?;
            Ok(Ok(()))
        })
        .await,
    )
}
