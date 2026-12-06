//! Sesiones: sellado con `auth_version`, estado de 2FA y administración de sesiones activas.
//! Se usa el driver `database` nativo: la tabla `sessions` ya guarda `user_id`, IP y navegador.

use laravel::db;
use laravel::prelude::Session;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::crypto::hmac_hex;
use super::throttle::now_secs;

const AUTH_VERSION: &str = "auth_version";
const TWO_FACTOR_PASSED_AT: &str = "two_factor_passed_at";
const PASSWORD_CONFIRMED_AT: &str = "password_confirmed_at";
const CHALLENGE: &str = "two_factor_challenge";
const PENDING_SECRET: &str = "pending_two_factor_secret";

/// La sesión guarda la versión de credenciales con la que se autenticó.
pub fn stamp(session: &Session, version: i32) {
    session.put(AUTH_VERSION, version);
}

pub fn stamped_version(session: &Session) -> Option<i32> {
    session.get::<i32>(AUTH_VERSION)
}

pub fn mark_two_factor_passed(session: &Session) {
    session.put(TWO_FACTOR_PASSED_AT, now_secs());
}

pub fn clear_two_factor_passed(session: &Session) {
    session.forget(TWO_FACTOR_PASSED_AT);
}

pub fn two_factor_passed(session: &Session) -> bool {
    session.get::<i64>(TWO_FACTOR_PASSED_AT).is_some()
}

pub fn mark_password_confirmed(session: &Session) {
    session.put(PASSWORD_CONFIRMED_AT, now_secs());
}

pub fn password_confirmed_within(session: &Session, minutes: i64) -> bool {
    session
        .get::<i64>(PASSWORD_CONFIRMED_AT)
        .is_some_and(|at| now_secs() - at <= minutes * 60)
}

/// Datos del desafío pendiente, tal como están en `two_factor_challenges` (fuente de verdad).
pub struct Challenge {
    pub user_id: i64,
    pub auth_version: i32,
    pub expires_at: i64,
}

/// Crea el desafío en la base y guarda en la sesión solo su id.
pub async fn create_challenge(
    session: &Session,
    user_id: i64,
    auth_version: i32,
    ttl_seconds: i64,
) -> laravel::Result<()> {
    let id = laravel::str::random(48);
    let (now, expires) = (
        super::throttle::ts(now_secs()),
        super::throttle::ts(now_secs() + ttl_seconds),
    );
    db::query!("INSERT INTO two_factor_challenges (id, user_id, auth_version, expires_at, created_at) VALUES ({id}, {user_id}, {auth_version}, {expires}, {now})")
        .insert()
        .await?;
    session.put(CHALLENGE, id);
    Ok(())
}

pub fn challenge_id(session: &Session) -> Option<String> {
    session.get::<String>(CHALLENGE)
}

pub async fn load_challenge(id: &str) -> laravel::Result<Option<Challenge>> {
    let row = db::query!("SELECT user_id, auth_version, expires_at FROM two_factor_challenges WHERE id = {id}")
        .select_one()
        .await?;
    row.map(|row| -> laravel::Result<Challenge> {
        let expires: Timestamp = row.try_get("expires_at")?;
        Ok(Challenge {
            user_id: row.try_get("user_id")?,
            auth_version: row.try_get("auth_version")?,
            expires_at: expires.as_second(),
        })
    })
    .transpose()
}

/// Bloquea la fila del desafío; `false` si ya no existe (otra petición lo consumió).
pub async fn lock_challenge(id: &str) -> laravel::Result<bool> {
    Ok(
        db::query!("SELECT 1 FROM two_factor_challenges WHERE id = {id} FOR UPDATE")
            .select_one()
            .await?
            .is_some(),
    )
}

pub async fn delete_challenge(id: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM two_factor_challenges WHERE id = {id}")
        .delete()
        .await?;
    Ok(())
}

pub async fn delete_challenges_for(user_id: i64) -> laravel::Result<()> {
    db::query!("DELETE FROM two_factor_challenges WHERE user_id = {user_id}")
        .delete()
        .await?;
    Ok(())
}

pub fn forget_challenge(session: &Session) {
    session.forget(CHALLENGE);
}

pub fn put_pending_secret(session: &Session, secret: &str) {
    session.put(PENDING_SECRET, secret);
}

pub fn pending_secret(session: &Session) -> Option<String> {
    session.get::<String>(PENDING_SECRET)
}

pub fn forget_pending_secret(session: &Session) {
    session.forget(PENDING_SECRET);
}

/// Borra todas las sesiones del usuario menos la actual.
pub async fn destroy_others(user_id: i64, current_id: &str) -> laravel::Result<u64> {
    db::query!("DELETE FROM sessions WHERE user_id = {user_id} AND id <> {current_id}")
        .delete()
        .await
}

/// Borra todas las sesiones del usuario.
pub async fn destroy_all(user_id: i64) -> laravel::Result<u64> {
    db::query!("DELETE FROM sessions WHERE user_id = {user_id}")
        .delete()
        .await
}

/// Id público de una sesión: HMAC del id real, que nunca sale de la API.
pub fn public_id(session_id: &str) -> String {
    hmac_hex("session-public-id", session_id)
}

#[derive(db::FromRow)]
struct Row {
    id: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    last_activity: Timestamp,
}

pub async fn list(user_id: i64, current_id: &str) -> laravel::Result<Vec<Value>> {
    let rows = db::query!("SELECT id, ip_address, user_agent, last_activity FROM sessions WHERE user_id = {user_id} ORDER BY last_activity DESC")
        .select_as::<Row>()
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "id": public_id(&row.id),
                "ip": row.ip_address.unwrap_or_default(),
                "browser": describe_agent(row.user_agent.as_deref().unwrap_or("")),
                "last_activity": row.last_activity.to_string(),
                "is_current": row.id == current_id,
            })
        })
        .collect())
}

/// Id real de la sesión del usuario que corresponde al id público.
pub async fn resolve_public_id(user_id: i64, public: &str) -> laravel::Result<Option<String>> {
    let ids = db::query!("SELECT id FROM sessions WHERE user_id = {user_id}")
        .select_as::<String>()
        .await?;
    Ok(ids
        .into_iter()
        .find(|id| super::crypto::constant_time_eq(&public_id(id), public)))
}

pub async fn destroy(session_id: &str) -> laravel::Result<()> {
    db::query!("DELETE FROM sessions WHERE id = {session_id}")
        .delete()
        .await?;
    Ok(())
}

/// "Chrome en Windows" a partir del User-Agent (sin dependencias).
pub fn describe_agent(agent: &str) -> String {
    let browser = if agent.contains("Edg/") {
        "Edge"
    } else if agent.contains("OPR/") || agent.contains("Opera") {
        "Opera"
    } else if agent.contains("Firefox/") {
        "Firefox"
    } else if agent.contains("Chrome/") || agent.contains("CriOS") {
        "Chrome"
    } else if agent.contains("Safari/") {
        "Safari"
    } else if agent.starts_with("curl") {
        "curl"
    } else {
        "Navegador desconocido"
    };
    let os = if agent.contains("Windows") {
        "Windows"
    } else if agent.contains("Android") {
        "Android"
    } else if agent.contains("iPhone") || agent.contains("iPad") {
        "iOS"
    } else if agent.contains("Mac OS X") || agent.contains("Macintosh") {
        "macOS"
    } else if agent.contains("Linux") || agent.contains("X11") {
        "Linux"
    } else {
        ""
    };
    if os.is_empty() {
        browser.to_owned()
    } else {
        format!("{browser} en {os}")
    }
}
