//! TOTP propio (SHA1, 6 dígitos, 30 s, ±1 paso) con anti-replay atómico y códigos de respaldo.

use laravel::crypt;
use laravel::db;
use qrcode::QrCode;
use qrcode::render::svg;
use totp_rs::{Algorithm, Secret, TOTP};

use super::crypto::{constant_time_eq, hmac_hex};
use super::throttle::{now_secs, ts};

const PERIOD: u64 = 30;
const RECOVERY_CODES: usize = 10;

fn totp(secret_base32: &str, account: &str) -> laravel::Result<TOTP> {
    let bytes = Secret::Encoded(secret_base32.to_owned())
        .to_bytes()
        .map_err(|e| laravel::abort_with(500, format!("secreto TOTP inválido: {e:?}")))?;
    TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        PERIOD,
        bytes,
        Some("Open SICAAD".to_owned()),
        account.to_owned(),
    )
    .map_err(|e| laravel::abort_with(500, format!("TOTP inválido: {e}")))
}

/// Nuevo secreto (base32) más su QR en SVG, para el enrolamiento.
pub fn new_secret(account: &str) -> laravel::Result<(String, String)> {
    let secret = Secret::generate_secret().to_encoded().to_string();
    let url = totp(&secret, account)?.get_url();
    let qr = QrCode::new(url.as_bytes()).map_err(|e| laravel::abort_with(500, format!("QR: {e}")))?;
    let svg = qr.render::<svg::Color>().min_dimensions(200, 200).build();
    Ok((secret, svg))
}

/// Paso (contador) que corresponde al código, dentro de la ventana ±1; `None` si no coincide.
pub fn matching_step(secret_base32: &str, code: &str) -> laravel::Result<Option<i64>> {
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    let totp = totp(secret_base32, "")?;
    let current = (now_secs() as u64) / PERIOD;
    let mut found = None;
    // Se recorren los tres pasos sin cortar para no filtrar cuál coincidió por tiempo.
    for step in [current - 1, current, current + 1] {
        let expected = totp.generate(step * PERIOD);
        if constant_time_eq(&expected, code) {
            found = Some(step as i64);
        }
    }
    Ok(found)
}

/// Guarda el secreto cifrado con la clave de la aplicación.
pub fn encrypt_secret(secret: &str) -> laravel::Result<String> {
    crypt::encrypt_string(secret)
}

pub fn decrypt_secret(stored: &str) -> laravel::Result<String> {
    crypt::decrypt_string(stored)
}

/// Anti-replay atómico (spec 01 #15): acepta el paso solo si avanza `two_factor_last_step`.
pub async fn consume_step(user_id: i64, step: i64) -> laravel::Result<bool> {
    let updated = db::query!(
        "UPDATE users SET two_factor_last_step = {step} \
         WHERE id = {user_id} AND (two_factor_last_step IS NULL OR two_factor_last_step < {step})"
    )
    .update()
    .await?;
    Ok(updated == 1)
}

/// Valida un código TOTP contra el secreto del usuario y lo consume (anti-replay).
pub async fn verify_and_consume(user_id: i64, stored_secret: &str, code: &str) -> laravel::Result<bool> {
    let secret = decrypt_secret(stored_secret)?;
    match matching_step(&secret, code)? {
        Some(step) => consume_step(user_id, step).await,
        None => Ok(false),
    }
}

fn recovery_hash(code: &str) -> String {
    hmac_hex("recovery-code", &code.trim().to_lowercase().replace('-', ""))
}

/// 10 códigos de respaldo en claro (se muestran una sola vez).
pub fn generate_recovery_codes() -> Vec<String> {
    (0..RECOVERY_CODES)
        .map(|_| {
            let raw = laravel::str::random(10).to_lowercase();
            format!("{}-{}", &raw[..5], &raw[5..])
        })
        .collect()
}

/// Reemplaza todos los códigos del usuario por `codes` (hasheados). Llamar dentro de una transacción.
pub async fn store_recovery_codes(user_id: i64, codes: &[String]) -> laravel::Result<()> {
    let now = ts(now_secs());
    db::query!("DELETE FROM two_factor_recovery_codes WHERE user_id = {user_id}")
        .delete()
        .await?;
    for code in codes {
        let hash = recovery_hash(code);
        db::query!(
            "INSERT INTO two_factor_recovery_codes (user_id, code_hash, created_at) VALUES ({user_id}, {hash}, {now})"
        )
        .insert()
        .await?;
    }
    Ok(())
}

/// Consumo atómico (spec 01 #16): una sola fila cambia de `used_at NULL` a la fecha actual.
pub async fn consume_recovery_code(user_id: i64, code: &str) -> laravel::Result<bool> {
    let (hash, now) = (recovery_hash(code), ts(now_secs()));
    let updated = db::query!(
        "UPDATE two_factor_recovery_codes SET used_at = {now} \
         WHERE id = (SELECT id FROM two_factor_recovery_codes \
                     WHERE user_id = {user_id} AND code_hash = {hash} AND used_at IS NULL ORDER BY id LIMIT 1) \
           AND used_at IS NULL"
    )
    .update()
    .await?;
    Ok(updated == 1)
}

/// Qué tipo de código se aceptó.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Totp,
    Recovery,
}

/// TOTP vigente (con anti-replay) o código de respaldo; consume lo que acepta. Debe llamarse dentro de
/// una transacción con la fila del usuario bloqueada para que consumo y cambios sean atómicos.
pub async fn verify_any(user: &super::users::AuthUser, code: &str) -> laravel::Result<Option<Method>> {
    let code = code.trim();
    if code.is_empty() {
        return Ok(None);
    }
    let secret = user.two_factor_secret.clone().unwrap_or_default();
    if !secret.is_empty() && verify_and_consume(user.id, &secret, code).await? {
        return Ok(Some(Method::Totp));
    }
    if consume_recovery_code(user.id, code).await? {
        return Ok(Some(Method::Recovery));
    }
    Ok(None)
}

/// Audita el consumo de un código de respaldo (sin el código).
pub async fn audit_recovery(user: &super::users::AuthUser, method: Option<Method>, ctx: &super::audit::Ctx) {
    if method == Some(Method::Recovery) {
        super::audit::record(
            super::audit::AuthEventKind::TwoFactorRecoveryUsed,
            Some(user.id),
            Some(&user.email),
            ctx,
            serde_json::json!({}),
        )
        .await;
    }
}
