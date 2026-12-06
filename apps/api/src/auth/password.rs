//! Política de contraseñas y verificación con coste uniforme.

use std::collections::VecDeque;
use std::sync::Mutex;

use laravel::hash::{self, PasswordHash};
use serde_json::{Value, json};

use crate::config::{self, auth_security::PASSWORD_MIN};

/// Hash señuelo precomputado (bcrypt con las rondas configuradas), uno por proceso.
static DECOY: Mutex<Option<(u32, String)>> = Mutex::new(None);

async fn decoy_hash() -> String {
    let rounds = laravel::config().hashing.rounds;
    if let Some((cached, hash)) = DECOY.lock().unwrap_or_else(|e| e.into_inner()).clone()
        && cached == rounds
    {
        return hash;
    }
    let hash = hash::make("señuelo-que-no-corresponde-a-nadie")
        .await
        .map(PasswordHash::into_string)
        .unwrap_or_default();
    *DECOY.lock().unwrap_or_else(|e| e.into_inner()) = Some((rounds, hash.clone()));
    hash
}

/// Verifica `password`. Con o sin usuario usable, la ruta es la misma: una sola `hash::check` contra el
/// hash real o contra el señuelo (usuario inexistente, inactivo o con contraseña mala hacen el mismo trabajo).
/// Se usa en TODAS las ramas del login (spec 01 #7).
pub async fn verify(trace_key: &str, password: &str, hash: Option<&PasswordHash>) -> bool {
    record_check(trace_key);
    let decoy;
    let (target, real) = match hash.filter(|h| !h.as_str().is_empty()) {
        Some(real) => (real.as_str(), true),
        None => {
            decoy = decoy_hash().await;
            (decoy.as_str(), false)
        }
    };
    let matches = hash::check(password, target).await;
    matches && real
}

// Trazas de verificación, solo para pruebas (acotadas). Permiten comprobar que se invoca en cada rama.
static CHECKS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

fn record_check(key: &str) {
    if laravel::config().app.env != laravel::config::app::Environment::Testing {
        return;
    }
    let mut checks = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
    if checks.len() >= 512 {
        checks.pop_front();
    }
    checks.push_back(key.to_owned());
}

/// Cuántas verificaciones se registraron para `key` (solo entorno de pruebas).
pub fn recorded_checks(key: &str) -> usize {
    CHECKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|k| *k == key)
        .count()
}

/// Errores de política: al menos 12 caracteres, letras y números; opcionalmente no filtrada (HIBP).
pub async fn policy_errors(password: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if password.chars().count() < PASSWORD_MIN {
        errors.push(format!("La contraseña debe tener al menos {PASSWORD_MIN} caracteres."));
    }
    if password.len() > laravel::hash::MAX_PASSWORD_BYTES {
        errors.push("La contraseña es demasiado larga.".to_owned());
    }
    if !password.chars().any(char::is_alphabetic) {
        errors.push("La contraseña debe incluir al menos una letra.".to_owned());
    }
    if !password.chars().any(|c| c.is_ascii_digit()) {
        errors.push("La contraseña debe incluir al menos un número.".to_owned());
    }
    if errors.is_empty() && config::auth_security().password_check_pwned && is_pwned(password).await {
        errors.push("Esta contraseña apareció en filtraciones públicas; elige otra.".to_owned());
    }
    errors
}

/// Respuesta 422 por política: `{ message, errors: { password: [...] } }`.
pub fn policy_body(errors: Vec<String>) -> Value {
    json!({ "message": errors.first().cloned().unwrap_or_default(), "errors": { "password": errors } })
}

/// k-anonimato de Have I Been Pwned: solo sale el prefijo de 5 caracteres del SHA-1.
async fn is_pwned(password: &str) -> bool {
    use sha1_smol_free::sha1_upper;
    let digest = sha1_upper(password);
    let (prefix, suffix) = digest.split_at(5);
    let url = format!("https://api.pwnedpasswords.com/range/{prefix}");
    match laravel::http::client::get(&url).await {
        Ok(response) if response.successful() => response
            .text()
            .lines()
            .any(|line| line.split(':').next() == Some(suffix)),
        // Si el servicio no responde no se bloquea el cambio de contraseña.
        _ => false,
    }
}

/// SHA-1 mínimo para HIBP (no es un uso criptográfico: lo exige el protocolo).
mod sha1_smol_free {
    pub fn sha1_upper(input: &str) -> String {
        use sha1::{Digest, Sha1};
        hex::encode_upper(Sha1::digest(input.as_bytes()))
    }
}
