//! Primitivas pequeñas: HMAC con APP_KEY, SHA-256, comparación en tiempo constante.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// HMAC-SHA256 (hex) de `value`, con la APP_KEY y un propósito que separa los usos.
pub fn hmac_hex(purpose: &str, value: &str) -> String {
    let key = laravel::config().app.key.clone().unwrap_or_default();
    let mut mac = Hmac::<Sha256>::new_from_slice(format!("open-sicaad:{purpose}:{key}").as_bytes())
        .expect("HMAC accepts any key length");
    mac.update(value.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn sha256_hex(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// Correo normalizado (trim + minúsculas) antes de cualquier límite o consulta (spec 01 #6).
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

/// Codifica un valor para una query string (conserva solo los caracteres no reservados).
pub fn percent_encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
