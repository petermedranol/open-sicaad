#![allow(dead_code)]

use app::auth::seed::{self, NewUser};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use totp_rs::{Algorithm, Secret, TOTP};

pub const PASSWORD: &str = "Correct-horse-42";

/// Usuario de la institución demo, sin plantel, con `level` en `settings.users` (un solo menú; el nivel ya no es
/// global). Para accesos distintos usa `bare` + `grant`.
pub async fn user(email: &str, level: &str) -> laravel::Result<i64> {
    let id = bare(email, None).await?;
    seed::grant(id, "settings.users", level).await?;
    Ok(id)
}

/// Usuario de un plantel (`campus` 0 = A, 1 = B) con `level` en `settings.users`.
pub async fn campus_user(email: &str, level: &str, campus: usize) -> laravel::Result<i64> {
    let id = bare(email, Some(campus)).await?;
    seed::grant(id, "settings.users", level).await?;
    Ok(id)
}

/// Usuario de la institución demo SIN ningún acceso; `campus` 0 = A, 1 = B.
pub async fn bare(email: &str, campus: Option<usize>) -> laravel::Result<i64> {
    let (institution, a, b) = seed::demo_institution().await?;
    seed::create_user(NewUser {
        email,
        name: "Usuario de prueba",
        password: PASSWORD,
        institution_id: institution,
        campus_id: campus.map(|index| [a, b][index]),
    })
    .await
}

pub async fn login(app: &Application, email: &str, password: &str) -> TestResponse {
    app.post("/api/auth/login")
        .json(json!({ "email": email, "password": password }))
        .await
}

pub async fn login_from(app: &Application, email: &str, password: &str, ip: [u8; 4]) -> TestResponse {
    app.post("/api/auth/login")
        .with_ip(ip)
        .json(json!({ "email": email, "password": password }))
        .await
}

/// Inicia sesión y devuelve la respuesta (lleva las cookies de la sesión autenticada).
pub async fn signed_in(app: &Application, email: &str) -> TestResponse {
    let response = login(app, email, PASSWORD).await;
    response.assert_ok();
    response
}

pub fn totp_at(secret: &str, unix: i64) -> String {
    let bytes = Secret::Encoded(secret.to_owned()).to_bytes().unwrap();
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, None, String::new())
        .unwrap()
        .generate(unix as u64)
}

pub fn now_unix() -> i64 {
    laravel::now().timestamp().as_second()
}

/// Activa el 2FA para el usuario: confirma contraseña, habilita y confirma con un código.
/// Devuelve `(secreto, códigos de respaldo, respuesta con la sesión)`.
pub async fn enroll_two_factor(app: &Application, email: &str) -> (String, Vec<String>, TestResponse) {
    let session = signed_in(app, email).await;
    let confirmed = app
        .post("/api/me/confirm-password")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD }))
        .await;
    confirmed.assert_no_content();
    let enabled = app
        .post("/api/me/two-factor/enable")
        .with_cookies_from(&confirmed)
        .await;
    enabled.assert_ok();
    let secret = enabled.json()["secret"].as_str().unwrap().to_owned();
    let confirm = app
        .post("/api/me/two-factor/confirm")
        .with_cookies_from(&enabled)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await;
    confirm.assert_ok();
    let codes = confirm.json()["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    (secret, codes, confirm)
}

pub async fn audit_count(event: &str) -> i64 {
    laravel::db::query!("SELECT COUNT(*) FROM auth_events WHERE event = {event}")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap_or(0)
}

/// Segunda institución con un plantel. Devuelve `(institución, plantel)`.
pub async fn other_institution() -> laravel::Result<(i64, i64)> {
    laravel::db::query!(
        "INSERT INTO institutions (name, short_name, slug) VALUES ('Otra institución', 'Otra', 'otra') ON CONFLICT (slug) DO NOTHING"
    )
    .insert()
    .await?;
    let institution = laravel::db::query!("SELECT id FROM institutions WHERE slug = 'otra'")
        .scalar::<i64>()
        .await?
        .unwrap();
    laravel::db::query!(
        "INSERT INTO campuses (institution_id, code, name) VALUES ({institution}, 'X', 'Plantel X') ON CONFLICT (institution_id, code) DO NOTHING"
    )
    .insert()
    .await?;
    let campus = laravel::db::query!("SELECT id FROM campuses WHERE institution_id = {institution} AND code = 'X'")
        .scalar::<i64>()
        .await?
        .unwrap();
    Ok((institution, campus))
}

/// Usuario de otra institución (con su plantel) y `level` en `settings.users`.
pub async fn foreign_user(email: &str, level: &str) -> laravel::Result<i64> {
    let (institution, campus) = other_institution().await?;
    let id = seed::create_user(NewUser {
        email,
        name: "Usuario de otra institución",
        password: PASSWORD,
        institution_id: institution,
        campus_id: Some(campus),
    })
    .await?;
    seed::grant(id, "settings.users", level).await?;
    Ok(id)
}

/// Contexto de acceso recién leído de la base (sin la memoización por petición).
pub async fn ctx(id: i64) -> app::auth::access::AccessContext {
    app::auth::access::AccessContext::load(id).await.unwrap()
}

// ---------------------------------------------------------------------------------------------------------
// Usuarios (docs/users/03)
// ---------------------------------------------------------------------------------------------------------

pub const LEVEL_NAMES: [&str; 5] = ["reader", "operator", "administrator", "super_admin", "platform_admin"];

/// Sesión de un usuario NUEVO con `level` en `settings.users` (plantel A por defecto; `campus` 0/1, `None` =
/// toda la institución). A `administrator`+ se les exige 2FA (D15), así que se enrola y queda satisfecho.
pub async fn actor(app: &Application, email: &str, level: &str, campus: Option<usize>) -> (i64, TestResponse) {
    let id = bare(email, campus).await.unwrap();
    seed::grant(id, "settings.users", level).await.unwrap();
    let rank = LEVEL_NAMES.iter().position(|l| *l == level).unwrap();
    let session = if rank >= 2 {
        enroll_two_factor(app, email).await.2
    } else {
        signed_in(app, email).await
    };
    (id, session)
}

pub async fn http_get(app: &Application, uri: &str, session: &TestResponse) -> TestResponse {
    app.get(uri).with_cookies_from(session).await
}

pub async fn http_post(app: &Application, uri: &str, session: &TestResponse, body: Value) -> TestResponse {
    app.post(uri).with_cookies_from(session).json(body).await
}

pub async fn http_put(app: &Application, uri: &str, session: &TestResponse, body: Value) -> TestResponse {
    app.put(uri).with_cookies_from(session).json(body).await
}

pub async fn http_delete(app: &Application, uri: &str, session: &TestResponse) -> TestResponse {
    app.delete(uri).with_cookies_from(session).await
}

/// ids de plantel A y B de la institución demo.
pub async fn campus_ids() -> (i64, i64) {
    let (_, a, b) = seed::demo_institution().await.unwrap();
    (a, b)
}

/// Cuántas filas de auditoría hay de `entity_type = user`, `entity_id` y `action`.
pub async fn user_audit(id: i64, action: &str) -> i64 {
    laravel::db::query!(
        "SELECT count(*) FROM audit_logs WHERE entity_type = 'user' AND entity_id = {id} AND action = {action}"
    )
    .scalar::<i64>()
    .await
    .unwrap()
    .unwrap_or(0)
}
