//! Operaciones sobre cuentas con jerarquía, alcance y "última administración efectiva" (reglas 4, 13, 15, 19).
//!
//! Son la capa de dominio que usarán los CRUD de usuarios y accesos (specs 03/04). La ruta sigue exigiendo
//! `menu.access`, pero cada operación vuelve a validar TODO dentro de su transacción:
//! - `SET LOCAL lock_timeout/statement_timeout` (ver `AuthSecurity`): al vencer, `Outcome::Busy` (503);
//! - `pg_advisory_xact_lock(ADMIN_LOCK)` y después las filas de actor y objetivo con `FOR UPDATE` en orden
//!   ascendente de id (sin interbloqueos) (regla 19 y 18);
//! - con las filas bloqueadas se revalida el actor: activo, `auth_version` de su sesión, 2FA si se le exige,
//!   nivel mínimo de la acción, alcance y jerarquía (reglas 4, 13, 15 y 18);
//! - cada cambio audita en la misma transacción: si la auditoría falla, todo se revierte (regla 23).

use laravel::db;
use serde_json::{Value, json};

use super::access::{self, AccessContext, Manage, PLATFORM_ADMIN};
use super::users;
use crate::audit::{self, Record};

/// Clave del bloqueo consultivo de la administración efectiva.
pub const ADMIN_LOCK: i64 = 0x5349_4341_4144_0001;
/// Menús que forman la "administración efectiva" (regla 19).
pub const ADMIN_MENUS: [&str; 2] = ["settings.accesses", "platform.institutions"];
const USERS_MENU: &str = "settings.users";
const ACCESSES_MENU: &str = "settings.accesses";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Inexistente o fuera del alcance del actor (404).
    NotFound,
    /// Jerarquía: el objetivo tiene más nivel, o el actor no tiene el nivel (403).
    Forbidden,
    /// Nadie se desactiva, elimina ni traslada a sí mismo (403).
    SelfAction,
    /// Dejaría al sistema sin platform_admin efectivo (409).
    LastEffectiveAdmin,
    /// Datos incoherentes (menú o nivel inexistente) (422).
    Invalid,
    /// No se obtuvo un bloqueo o la consulta pasó el tiempo límite: reintentable (503).
    Busy,
}

impl Outcome {
    /// Código HTTP que corresponde al resultado (`Done` = 200).
    pub fn status(self) -> u16 {
        match self {
            Outcome::Done => 200,
            Outcome::NotFound => 404,
            Outcome::Forbidden | Outcome::SelfAction => 403,
            Outcome::LastEffectiveAdmin => 409,
            Outcome::Invalid => 422,
            Outcome::Busy => 503,
        }
    }
}

/// Quién opera y con qué sesión: se revalida DENTRO de la transacción.
#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    pub id: i64,
    pub ip: Option<&'a str>,
    /// `auth_version` con la que se selló la sesión (`None` = sin sesión: comandos y pruebas).
    pub auth_version: Option<i32>,
    /// ¿La sesión pasó el 2FA? (solo importa si al actor se le exige).
    pub two_factor_passed: bool,
}

impl<'a> Actor<'a> {
    /// Actor de confianza sin sesión (comandos, pruebas): no se comprueba versión de credenciales ni 2FA de sesión
    /// (sí activo, alcance, jerarquía y nivel mínimo).
    pub fn trusted(id: i64) -> Self {
        Self {
            id,
            ip: None,
            auth_version: None,
            two_factor_passed: true,
        }
    }

    /// Actor de una petición HTTP.
    pub fn from_session(user: &users::AuthUser, session: &laravel::prelude::Session, ip: Option<&'a str>) -> Self {
        Self {
            id: user.id,
            ip,
            auth_version: super::sessions::stamped_version(session),
            two_factor_passed: super::sessions::two_factor_passed(session),
        }
    }
}

/// Inicio de toda transacción con bloqueos: tiempos límite locales (5 s / 15 s por defecto) y bloqueo global.
pub async fn begin_guarded() -> laravel::Result<()> {
    set_timeouts().await?;
    lock_admin().await
}

/// Solo los tiempos límite locales (para operaciones que no tocan la administración efectiva: no toman
/// el bloqueo global).
pub async fn set_timeouts() -> laravel::Result<()> {
    let config = crate::config::auth_security();
    let (lock, statement) = (
        config.lock_timeout_ms.to_string(),
        config.statement_timeout_ms.to_string(),
    );
    db::query!("SELECT set_config('lock_timeout', {lock}, true)")
        .select_one()
        .await?;
    db::query!("SELECT set_config('statement_timeout', {statement}, true)")
        .select_one()
        .await?;
    Ok(())
}

/// Convierte un tiempo límite de bloqueo o de consulta en `Outcome::Busy` (el resto de errores se propagan).
pub fn busy(result: laravel::Result<Outcome>) -> laravel::Result<Outcome> {
    match result {
        Err(error) if is_timeout(&error.to_string()) => Ok(Outcome::Busy),
        other => other,
    }
}

pub fn is_timeout(message: &str) -> bool {
    message.contains("lock timeout") || message.contains("statement timeout")
}

/// Toma el bloqueo global de la administración efectiva (se libera al terminar la transacción).
pub async fn lock_admin() -> laravel::Result<()> {
    db::query!("SELECT pg_advisory_xact_lock({ADMIN_LOCK})")
        .select_one()
        .await?;
    Ok(())
}

/// Usuarios activos con `platform_admin` en AMBOS menús de administración (activos), suponiendo que
/// `excluded` ya no cuenta y que la concesión `(revoked_user, revoked_menu)` ya no existe. Llamar con el
/// bloqueo tomado y dentro de la transacción.
pub async fn effective_admins_left(excluded: Option<i64>, revoked: Option<(i64, &str)>) -> laravel::Result<i64> {
    let excluded = excluded.unwrap_or(0);
    let (revoked_user, revoked_menu) = revoked.map_or((0, ""), |(user, menu)| (user, menu));
    let (m1, m2) = (ADMIN_MENUS[0], ADMIN_MENUS[1]);
    Ok(db::query!(
        "SELECT count(*) FROM users u \
         WHERE u.is_active AND u.deleted_at IS NULL AND u.id <> {excluded} \
           AND EXISTS (SELECT 1 FROM menu_user_access a JOIN menus m ON m.id = a.menu_id AND m.is_active \
                       JOIN access_levels l ON l.id = a.access_level_id \
                       WHERE a.user_id = u.id AND m.key = {m1} AND l.key = 'platform_admin' \
                         AND NOT (a.user_id = {revoked_user} AND m.key = {revoked_menu})) \
           AND EXISTS (SELECT 1 FROM menu_user_access a JOIN menus m ON m.id = a.menu_id AND m.is_active \
                       JOIN access_levels l ON l.id = a.access_level_id \
                       WHERE a.user_id = u.id AND m.key = {m2} AND l.key = 'platform_admin' \
                         AND NOT (a.user_id = {revoked_user} AND m.key = {revoked_menu}))"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0))
}

/// ¿Esta operación dejaría al sistema SIN administración efectiva habiéndola? (Si ya no había ninguna, p. ej.
/// antes del arranque, no se bloquea nada que no la empeore.) Llamar con el bloqueo tomado.
pub async fn would_empty_admins(excluded: Option<i64>, revoked: Option<(i64, &str)>) -> laravel::Result<bool> {
    let before = effective_admins_left(None, None).await?;
    let after = effective_admins_left(excluded, revoked).await?;
    Ok(after < 1 && before > after)
}

pub struct Prepared {
    pub context: AccessContext,
    /// Fila del objetivo bloqueada: valores vigentes.
    pub row: users::AuthUser,
}

/// Qué objetivos acepta `prepare`: los vivos (casi todo) o los eliminados (restaurar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetState {
    Live,
    Deleted,
}

/// Revalida al actor con SU fila ya bloqueada: activo, versión de credenciales de su sesión y 2FA. Devuelve
/// su contexto de acceso vigente. Para operaciones sin objetivo (crear) y como primera parte de `prepare`.
pub async fn validate_actor(
    actor: Actor<'_>,
    actor_row: Option<users::AuthUser>,
) -> laravel::Result<Result<AccessContext, Outcome>> {
    let Some(actor_row) = actor_row.filter(|row| row.is_active) else {
        return Ok(Err(Outcome::Forbidden));
    };
    if actor
        .auth_version
        .is_some_and(|version| version != actor_row.auth_version)
    {
        return Ok(Err(Outcome::Forbidden));
    }
    let context = AccessContext::load(actor.id).await?;
    let required = context.two_factor_required(&crate::config::auth_security().two_factor_required);
    // Sin sesión (`auth_version == None`: comandos y pruebas) no hay 2FA de sesión que comprobar.
    if actor.auth_version.is_some() && required && !(actor_row.two_factor_enabled() && actor.two_factor_passed) {
        return Ok(Err(Outcome::Forbidden));
    }
    Ok(Ok(context))
}

/// Bloquea solo al actor (operaciones sin objetivo) y lo revalida.
pub async fn prepare_actor(actor: Actor<'_>) -> laravel::Result<Result<AccessContext, Outcome>> {
    let row = users::lock(actor.id).await?;
    validate_actor(actor, row).await
}

/// Bloquea actor y objetivo en orden ascendente de id y revalida al actor con las filas bloqueadas: activo,
/// versión de credenciales de su sesión, 2FA, alcance, jerarquía y nivel mínimo de la acción.
pub async fn prepare(
    actor: Actor<'_>,
    target_id: i64,
    state: TargetState,
    menu_key: &str,
    min_level: &str,
    self_forbidden: bool,
) -> laravel::Result<Result<Prepared, Outcome>> {
    let mut actor_row = None;
    let mut target_row = None;
    let mut ids = [actor.id, target_id];
    ids.sort_unstable();
    for (index, id) in ids.into_iter().enumerate() {
        if index == 1 && id == ids[0] {
            break;
        }
        let row = if id == target_id && state == TargetState::Deleted {
            users::lock_deleted(id).await?
        } else {
            users::lock(id).await?
        };
        if id == actor.id {
            actor_row = row.clone();
        }
        if id == target_id {
            target_row = row;
        }
    }
    let context = match validate_actor(actor, actor_row).await? {
        Ok(context) => context,
        Err(outcome) => return Ok(Err(outcome)),
    };
    let Some(row) = target_row else {
        return Ok(Err(Outcome::NotFound));
    };
    let Some(target) = access::target_in(target_id, state == TargetState::Deleted).await? else {
        return Ok(Err(Outcome::NotFound));
    };
    match access::can_manage(&context, &target, menu_key) {
        Manage::NotFound => return Ok(Err(Outcome::NotFound)),
        Manage::Forbidden => return Ok(Err(Outcome::Forbidden)),
        Manage::Allowed => {}
    }
    if !context.allows(menu_key, min_level) {
        return Ok(Err(Outcome::Forbidden));
    }
    if self_forbidden && actor.id == target_id {
        return Ok(Err(Outcome::SelfAction));
    }
    Ok(Ok(Prepared { context, row }))
}

fn user_json(row: &users::AuthUser, is_active: bool) -> Value {
    json!({ "name": row.name, "email": row.email, "institution_id": row.institution_id,
            "campus_id": row.campus_id, "is_active": is_active })
}

/// Desactiva o reactiva (D3). El trigger `users_guard_activation` sube `auth_version` y cierra sesiones.
pub async fn set_active(actor: Actor<'_>, target_id: i64, active: bool) -> laravel::Result<Outcome> {
    busy(set_active_inner(actor, target_id, active).await)
}

async fn set_active_inner(actor: Actor<'_>, target_id: i64, active: bool) -> laravel::Result<Outcome> {
    db::transaction(async |_| -> laravel::Result<Outcome> {
        begin_guarded().await?;
        let prepared = match prepare(actor, target_id, TargetState::Live, USERS_MENU, "administrator", true).await? {
            Ok(prepared) => prepared,
            Err(outcome) => return Ok(outcome),
        };
        if !active && would_empty_admins(Some(target_id), None).await? {
            return Ok(Outcome::LastEffectiveAdmin);
        }
        let actor_id = actor.id.to_string();
        db::query!("SELECT set_config('app.actor_id', {actor_id}, true)")
            .select_one()
            .await?;
        let now = laravel::now().timestamp();
        db::query!("UPDATE users SET is_active = {active}, updated_at = {now} WHERE id = {target_id}")
            .update()
            .await?;
        audit::record(Record {
            actor: Some(actor.id),
            entity_type: "user",
            entity_id: target_id,
            action: if active { "reactivated" } else { "deactivated" },
            before: &user_json(&prepared.row, prepared.row.is_active),
            after: &user_json(&prepared.row, active),
            fields: &["is_active"],
            meta: Value::Null,
            ip: actor.ip,
        })
        .await?;
        Ok(Outcome::Done)
    })
    .await
}

/// Eliminación lógica (D3, solo super_admin+: lo exige la ruta). Nunca borrado físico.
pub async fn soft_delete(actor: Actor<'_>, target_id: i64) -> laravel::Result<Outcome> {
    busy(soft_delete_inner(actor, target_id).await)
}

async fn soft_delete_inner(actor: Actor<'_>, target_id: i64) -> laravel::Result<Outcome> {
    db::transaction(async |_| -> laravel::Result<Outcome> {
        begin_guarded().await?;
        let prepared = match prepare(actor, target_id, TargetState::Live, USERS_MENU, "super_admin", true).await? {
            Ok(prepared) => prepared,
            Err(outcome) => return Ok(outcome),
        };
        if would_empty_admins(Some(target_id), None).await? {
            return Ok(Outcome::LastEffectiveAdmin);
        }
        let actor_id = actor.id.to_string();
        db::query!("SELECT set_config('app.actor_id', {actor_id}, true)")
            .select_one()
            .await?;
        let now = laravel::now().timestamp();
        db::query!("UPDATE users SET deleted_at = {now}, is_active = false, updated_at = {now} WHERE id = {target_id}")
            .update()
            .await?;
        audit::record(Record {
            actor: Some(actor.id),
            entity_type: "user",
            entity_id: target_id,
            action: "deleted",
            before: &user_json(&prepared.row, prepared.row.is_active),
            after: &user_json(&prepared.row, false),
            fields: &["is_active"],
            meta: Value::Null,
            ip: actor.ip,
        })
        .await?;
        Ok(Outcome::Done)
    })
    .await
}

/// Traslado (regla 15): origen y destino en el alcance del actor (leídos de la base dentro de la transacción),
/// el plantel pertenece a la institución, nadie se traslada a sí mismo y otra institución solo por platform_admin.
pub async fn transfer(
    actor: Actor<'_>,
    target_id: i64,
    to_institution: i64,
    to_campus: Option<i64>,
) -> laravel::Result<Outcome> {
    busy(transfer_inner(actor, target_id, to_institution, to_campus).await)
}

async fn transfer_inner(
    actor: Actor<'_>,
    target_id: i64,
    to_institution: i64,
    to_campus: Option<i64>,
) -> laravel::Result<Outcome> {
    db::transaction(async |_| -> laravel::Result<Outcome> {
        begin_guarded().await?;
        let prepared = match prepare(actor, target_id, TargetState::Live, USERS_MENU, "administrator", true).await? {
            Ok(prepared) => prepared,
            Err(outcome) => return Ok(outcome),
        };
        let Prepared { context, row } = prepared;
        // Destino inexistente, incoherente (plantel de otra institución) o fuera de alcance: la MISMA respuesta
        // (404), sin revelar si existe. Una institución distinta nunca está en el alcance de quien no es
        // platform_admin, así que ese caso también cae aquí. La FK compuesta garantiza la coherencia al escribir.
        let institution_exists = db::query!("SELECT 1 FROM institutions WHERE id = {to_institution}")
            .select_one()
            .await?
            .is_some();
        let campus_ok = match to_campus {
            Some(campus) => db::query!("SELECT 1 FROM campuses WHERE id = {campus} AND institution_id = {to_institution}")
                .select_one()
                .await?
                .is_some(),
            None => true,
        };
        if !institution_exists || !campus_ok || !context.scope(USERS_MENU).allows(to_institution, to_campus) {
            return Ok(Outcome::NotFound);
        }
        let now = laravel::now().timestamp();
        db::query!(
            "UPDATE users SET institution_id = {to_institution}, campus_id = {to_campus}, updated_at = {now} WHERE id = {target_id}"
        )
        .update()
        .await?;
        let before = user_json(&row, row.is_active);
        let mut after = before.clone();
        after["institution_id"] = json!(to_institution);
        after["campus_id"] = json!(to_campus);
        audit::record(Record {
            actor: Some(actor.id),
            entity_type: "user",
            entity_id: target_id,
            action: "transferred",
            before: &before,
            after: &after,
            fields: &["institution_id", "campus_id"],
            meta: Value::Null,
            ip: actor.ip,
        })
        .await?;
        Ok(Outcome::Done)
    })
    .await
}

/// Concede o cambia el nivel de `user` en `menu_key` (`Some(level)`) o lo revoca (`None`). Regla 26 (por
/// concesión): el actor necesita en ese menú un nivel >= al anterior y al nuevo (D12); alcance y jerarquía
/// sobre `settings.accesses`; la administración efectiva se protege con el bloqueo (regla 19).
pub async fn set_grant(
    actor: Actor<'_>,
    target_id: i64,
    menu_key: &str,
    level: Option<&str>,
) -> laravel::Result<Outcome> {
    busy(set_grant_inner(actor, target_id, menu_key, level).await)
}

async fn set_grant_inner(
    actor: Actor<'_>,
    target_id: i64,
    menu_key: &str,
    level: Option<&str>,
) -> laravel::Result<Outcome> {
    db::transaction(async |_| -> laravel::Result<Outcome> {
        begin_guarded().await?;
        let prepared = match prepare(actor, target_id, TargetState::Live, ACCESSES_MENU, "administrator", false).await? {
            Ok(prepared) => prepared,
            Err(outcome) => return Ok(outcome),
        };
        let Prepared { context, row } = prepared;
        let new_priority = match level {
            Some(key) => match context.catalog.iter().find(|candidate| candidate.key == key) {
                Some(found) => Some(found.priority),
                None => return Ok(Outcome::Invalid),
            },
            None => None,
        };
        if db::query!("SELECT 1 FROM menus WHERE key = {menu_key}").select_one().await?.is_none() {
            return Ok(Outcome::Invalid);
        }
        let previous = db::query!(
            "SELECT al.key, al.priority FROM menu_user_access mua JOIN menus m ON m.id = mua.menu_id \
             JOIN access_levels al ON al.id = mua.access_level_id WHERE mua.user_id = {target_id} AND m.key = {menu_key}"
        )
        .select_one()
        .await?
        .map(|row| -> laravel::Result<(String, i32)> { Ok((row.try_get("key")?, row.try_get("priority")?)) })
        .transpose()?;
        if previous.is_none() && new_priority.is_none() {
            return Ok(Outcome::NotFound);
        }
        // Nadie reparte más de lo que tiene: nivel del actor en ESE menú >= anterior y nuevo.
        let Some(actor_level) = context.level(menu_key) else { return Ok(Outcome::Forbidden) };
        let needed = previous.as_ref().map_or(0, |(_, p)| *p).max(new_priority.unwrap_or(0));
        if actor_level.priority < needed {
            return Ok(Outcome::Forbidden);
        }
        // ¿Deja de ser platform_admin en un menú de administración?
        let removes_admin = previous.as_ref().is_some_and(|(key, _)| key == PLATFORM_ADMIN)
            && level != Some(PLATFORM_ADMIN)
            && ADMIN_MENUS.contains(&menu_key);
        if removes_admin && would_empty_admins(None, Some((target_id, menu_key))).await? {
            return Ok(Outcome::LastEffectiveAdmin);
        }
        match level {
            Some(key) => {
                let actor_id = actor.id;
                db::query!(
                    "INSERT INTO menu_user_access (user_id, menu_id, access_level_id, granted_by) \
                     SELECT {target_id}, m.id, al.id, {actor_id} FROM menus m, access_levels al WHERE m.key = {menu_key} AND al.key = {key} \
                     ON CONFLICT (user_id, menu_id) DO UPDATE SET access_level_id = EXCLUDED.access_level_id, \
                        granted_by = EXCLUDED.granted_by, updated_at = now()"
                )
                .insert()
                .await?;
            }
            None => {
                db::query!(
                    "DELETE FROM menu_user_access WHERE user_id = {target_id} AND menu_id = (SELECT id FROM menus WHERE key = {menu_key})"
                )
                .delete()
                .await?;
            }
        }
        let scope = |level: Option<&str>| json!({ "institution_id": row.institution_id, "campus_id": row.campus_id, "level": level });
        let before_level = previous.as_ref().map(|(key, _)| key.as_str());
        audit::record(Record {
            actor: Some(actor.id),
            entity_type: "access",
            entity_id: target_id,
            action: match (before_level, level) {
                (None, _) => "granted",
                (Some(_), Some(_)) => "changed",
                (Some(_), None) => "revoked",
            },
            before: &scope(before_level),
            after: &scope(level),
            fields: &["level"],
            meta: json!({ "menu_key": menu_key }),
            ip: actor.ip,
        })
        .await?;
        Ok(Outcome::Done)
    })
    .await
}

/// Revoca la concesión de `menu_key`.
pub async fn revoke_grant(actor: Actor<'_>, target_id: i64, menu_key: &str) -> laravel::Result<Outcome> {
    set_grant(actor, target_id, menu_key, None).await
}
