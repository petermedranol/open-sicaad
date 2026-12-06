//! Perfil de la persona autenticada: datos, menús, contraseña y sesiones activas.

use laravel::auth::Auth;
use laravel::db;
use laravel::hash;
use laravel::http::NoContent;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::{Value, json};

use crate::auth::audit::{self, AuthEventKind, Ctx};
use crate::auth::throttle::{now_secs, ts};
use crate::auth::{AuthUser, access, password, sessions, users};
use crate::config;
use crate::http::support;

pub async fn show(auth: Auth<AuthUser>, session: Session) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let (institution_id, campus_id) = (user.institution_id, user.campus_id);

    let institution = db::query!("SELECT id, name, short_name, slug FROM institutions WHERE id = {institution_id}")
        .select_one()
        .await?
        .map(|row| -> laravel::Result<Value> {
            Ok(
                json!({ "id": row.try_get::<i64>("id")?, "name": row.try_get::<String>("name")?,
                       "short_name": row.try_get::<String>("short_name")?, "slug": row.try_get::<String>("slug")? }),
            )
        })
        .transpose()?;
    let campus = match campus_id {
        Some(id) => db::query!("SELECT id, code, name FROM campuses WHERE id = {id}")
            .select_one()
            .await?
            .map(|row| -> laravel::Result<Value> {
                Ok(json!({ "id": row.try_get::<i64>("id")?, "code": row.try_get::<String>("code")?, "name": row.try_get::<String>("name")? }))
            })
            .transpose()?,
        None => None,
    };

    // Un error de acceso se trata como "exigir 2FA" (regla 17) y sin nivel máximo.
    let context = access::current(user.id).await;
    let max_level = context
        .as_ref()
        .ok()
        .and_then(|context| context.max_level())
        .map(|level| json!({ "key": level.key, "name": level.name }));
    let required = context.as_ref().map_or(true, |context| {
        context.two_factor_required(&config::auth_security().two_factor_required)
    });
    let enabled = user.two_factor_enabled();
    Ok(Json(json!({
        "user": support::user_json(&user),
        "max_level": max_level,
        "institution": institution,
        "campus": campus,
        "two_factor": { "enabled": enabled, "required": required, "satisfied": enabled && sessions::two_factor_passed(&session) },
    }))
    .into_response())
}

/// Árbol de menús activos con el nivel del usuario en cada uno (incluye los `is_self`, con `reader` implícito).
pub async fn menus(auth: Auth<AuthUser>) -> laravel::Result<Json<Value>> {
    let user = auth.user().await?.or_abort(401)?;
    let context = access::current(user.id).await?;

    let rows = db::query!(
        "SELECT m.id, m.parent_id, m.key, m.label, m.icon, m.route \
         FROM menus m WHERE m.is_active ORDER BY m.sort_order, m.id"
    )
    .select()
    .await?;

    struct Node {
        id: i64,
        parent: Option<i64>,
        json: Value,
        visible: bool,
    }
    let mut nodes = Vec::new();
    for row in rows {
        let key: String = row.try_get("key")?;
        let level = context.level(&key);
        nodes.push(Node {
            id: row.try_get("id")?,
            parent: row.try_get("parent_id")?,
            visible: level.is_some(),
            json: json!({ "key": key, "label": row.try_get::<String>("label")?,
                          "icon": row.try_get::<Option<String>>("icon")?, "route": row.try_get::<Option<String>>("route")?,
                          "level": level.map(|level| level.key), "is_self": context.grants.iter().any(|g| g.menu_key == key && g.is_self),
                          "children": [] }),
        });
    }
    // Un menú contenedor se muestra si algún descendiente es visible.
    let ids: Vec<(i64, Option<i64>)> = nodes.iter().map(|n| (n.id, n.parent)).collect();
    for index in 0..nodes.len() {
        if nodes[index].visible {
            let mut parent = nodes[index].parent;
            while let Some(parent_id) = parent {
                if let Some(p) = nodes.iter_mut().find(|n| n.id == parent_id) {
                    p.visible = true;
                }
                parent = ids.iter().find(|(id, _)| *id == parent_id).and_then(|(_, p)| *p);
            }
        }
    }
    fn build(nodes: &[Node], parent: Option<i64>) -> Vec<Value> {
        nodes
            .iter()
            .filter(|n| n.visible && n.parent == parent)
            .map(|n| {
                let mut value = n.json.clone();
                value["children"] = Value::Array(build(nodes, Some(n.id)));
                value
            })
            .collect()
    }
    Ok(Json(Value::Array(build(&nodes, None))))
}

/// Límite para acciones sensibles por usuario (contraseña actual, códigos): 10/min.
pub async fn sensitive_limit(user_id: i64) -> laravel::Result<Option<Response>> {
    match rate_limit::attempt(&format!("sensitive:{user_id}"), Limit::per_minute(10)).await? {
        Ok(_) => Ok(None),
        Err(limited) => Ok(Some(support::too_many(limited.retry_after().as_secs() as i64))),
    }
}

#[laravel::input]
struct ConfirmInput {
    password: Option<String>,
}

pub async fn confirm_password(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    let input: ConfirmInput = request.parse()?;
    if !user.check_password(input.password.as_deref().unwrap_or("")).await {
        return Ok(support::validation("password", "La contraseña es incorrecta."));
    }
    sessions::mark_password_confirmed(&session);
    audit::record(
        AuthEventKind::PasswordConfirmed,
        Some(user.id),
        Some(&user.email),
        &Ctx::of(&request),
        json!({}),
    )
    .await;
    Ok(NoContent.into_response())
}

#[laravel::input]
struct ChangePasswordInput {
    current_password: Option<String>,
    password: Option<String>,
    password_confirmation: Option<String>,
}

pub async fn update_password(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    let input: ChangePasswordInput = request.parse()?;
    if !user
        .check_password(input.current_password.as_deref().unwrap_or(""))
        .await
    {
        return Ok(support::validation(
            "current_password",
            "La contraseña actual es incorrecta.",
        ));
    }
    let new_password = input.password.unwrap_or_default();
    if input.password_confirmation.as_deref() != Some(new_password.as_str()) {
        return Ok(support::validation("password", "La confirmación no coincide."));
    }
    let errors = password::policy_errors(&new_password).await;
    if !errors.is_empty() {
        return Ok(support::error(422, password::policy_body(errors)));
    }

    let new_hash = hash::make(&new_password).await?;
    let (id, now, current_id) = (user.id, ts(now_secs()), session.id());

    // Fila bloqueada y revalidada (activa, misma versión y mismo hash que se verificó): un reset o un
    // cambio concurrentes no pueden ser pisados por esta petición.
    let version = db::transaction(async |_| -> laravel::Result<Option<i32>> {
        if users::lock_current(&user, true).await?.is_none() {
            return Ok(None);
        }
        db::query!(
            "UPDATE users SET password = {new_hash}, password_changed_at = {now}, updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await?;
        let version = users::bump_auth_version(id).await?;
        sessions::destroy_others(id, &current_id).await?;
        sessions::delete_challenges_for(id).await?;
        Ok(Some(version))
    })
    .await?;
    let Some(version) = version else {
        return Ok(support::unauthenticated());
    };

    // Se vuelve a iniciar la sesión actual (nuevo id y huella del hash).
    let fresh = users::find(user.id).await?.or_abort(401)?;
    let two_factor_passed = sessions::two_factor_passed(&session);
    auth.login(&fresh).await?;
    sessions::stamp(&session, version);
    if two_factor_passed {
        sessions::mark_two_factor_passed(&session);
    }
    audit::record(
        AuthEventKind::PasswordChanged,
        Some(user.id),
        Some(&user.email),
        &Ctx::of(&request),
        json!({}),
    )
    .await;
    Ok(NoContent.into_response())
}

const PREFERENCES_MAX_BYTES: usize = 16 * 1024;
const PREFERENCES_MAX_DEPTH: usize = 5;
const PREFERENCES_MAX_KEY: usize = 64;

/// Profundidad del valor (un objeto o arreglo vacío cuenta 1) y claves demasiado largas.
fn check_preferences(value: &Value, depth: usize) -> Result<(), &'static str> {
    if depth > PREFERENCES_MAX_DEPTH {
        return Err("Las preferencias superan la profundidad máxima (5).");
    }
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                if key.chars().count() > PREFERENCES_MAX_KEY {
                    return Err("Una clave de preferencias supera 64 caracteres.");
                }
                check_preferences(inner, depth + 1)?;
            }
        }
        Value::Array(items) => {
            for inner in items {
                check_preferences(inner, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// `GET /api/me/preferences`: preferencias de interfaz de la propia persona.
pub async fn preferences_show(auth: Auth<AuthUser>) -> laravel::Result<Json<Value>> {
    let user = auth.user().await?.or_abort(401)?;
    let id = user.id;
    let row =
        db::query!("SELECT preferences::text AS preferences, updated_at FROM user_preferences WHERE user_id = {id}")
            .select_one()
            .await?;
    Ok(Json(match row {
        Some(row) => {
            let text: String = row.try_get("preferences")?;
            let updated: laravel::time::Timestamp = row.try_get("updated_at")?;
            json!({ "preferences": serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({})), "updated_at": updated.to_string() })
        }
        None => json!({ "preferences": {}, "updated_at": null }),
    }))
}

/// `PUT /api/me/preferences { preferences }`: reemplaza el objeto completo (≤ 16 KB, profundidad ≤ 5, claves ≤ 64).
pub async fn preferences_update(auth: Auth<AuthUser>, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let body: Value = match request.content().and_then(|bytes| serde_json::from_slice(bytes).ok()) {
        Some(body) => body,
        None => return Ok(support::validation("preferences", "El cuerpo debe ser JSON.")),
    };
    let Some(preferences) = body.get("preferences").filter(|value| value.is_object()) else {
        return Ok(support::validation(
            "preferences",
            "Las preferencias deben ser un objeto JSON.",
        ));
    };
    let text = serde_json::to_string(preferences)?;
    if text.len() > PREFERENCES_MAX_BYTES {
        return Ok(support::validation("preferences", "Las preferencias superan 16 KB."));
    }
    if let Err(message) = check_preferences(preferences, 1) {
        return Ok(support::validation("preferences", message));
    }
    let (id, now) = (user.id, ts(now_secs()));
    db::query!(
        "INSERT INTO user_preferences (user_id, preferences, updated_at) VALUES ({id}, {text}::jsonb, {now}) \
         ON CONFLICT (user_id) DO UPDATE SET preferences = EXCLUDED.preferences, updated_at = EXCLUDED.updated_at"
    )
    .update()
    .await?;
    Ok(Json(json!({ "updated_at": now.to_string() })).into_response())
}

pub async fn list_sessions(auth: Auth<AuthUser>, session: Session) -> laravel::Result<Json<Value>> {
    let user = auth.user().await?.or_abort(401)?;
    Ok(Json(Value::Array(sessions::list(user.id, &session.id()).await?)))
}

pub async fn destroy_session(
    auth: Auth<AuthUser>,
    session: Session,
    Params(public_id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let Some(real_id) = sessions::resolve_public_id(user.id, &public_id).await? else {
        return Ok(support::message(404, "Sesión no encontrada."));
    };
    let is_current = real_id == session.id();
    sessions::destroy(&real_id).await?;
    audit::record(
        AuthEventKind::SessionRevoked,
        Some(user.id),
        Some(&user.email),
        &Ctx::of(&request),
        json!({ "scope": "one" }),
    )
    .await;
    if is_current {
        session.invalidate()?;
    }
    Ok(NoContent.into_response())
}

#[laravel::input]
struct PasswordOnly {
    password: Option<String>,
}

/// Cierra todas las demás sesiones (requiere contraseña) e incrementa `auth_version`.
pub async fn destroy_other_sessions(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    let input: PasswordOnly = request.parse()?;
    if !user.check_password(input.password.as_deref().unwrap_or("")).await {
        return Ok(support::validation("password", "La contraseña es incorrecta."));
    }
    let version = users::bump_auth_version(user.id).await?;
    sessions::stamp(&session, version);
    sessions::destroy_others(user.id, &session.id()).await?;
    audit::record(
        AuthEventKind::SessionRevoked,
        Some(user.id),
        Some(&user.email),
        &Ctx::of(&request),
        json!({ "scope": "others" }),
    )
    .await;
    Ok(NoContent.into_response())
}
