//! `CaptchaVerifier` con drivers `none` (por defecto), `turnstile` y `hcaptcha` (spec 01 #11).

use laravel::http::client;
use serde_json::Value;

use crate::config;

pub fn driver() -> String {
    config::auth_security().captcha_driver.to_lowercase()
}

/// ¿Hay un driver real configurado?
pub fn enabled() -> bool {
    matches!(driver().as_str(), "turnstile" | "hcaptcha")
}

/// Verifica el token. Con driver `none` siempre es válido. Cualquier error de red cuenta como inválido.
pub async fn verify(token: Option<&str>, ip: &str) -> bool {
    let cfg = config::auth_security();
    let url = match cfg.captcha_driver.to_lowercase().as_str() {
        "turnstile" => "https://challenges.cloudflare.com/turnstile/v0/siteverify",
        "hcaptcha" => "https://hcaptcha.com/siteverify",
        _ => return true,
    };
    let Some(token) = token.filter(|token| !token.is_empty()) else {
        return false;
    };
    let secret = cfg.captcha_secret.clone().unwrap_or_default();

    let response = client::post(url)
        .form([("secret", secret.as_str()), ("response", token), ("remoteip", ip)])
        .await;
    match response {
        Ok(response) if response.successful() => response
            .json::<Value>()
            .ok()
            .and_then(|body| body.get("success").and_then(Value::as_bool))
            .unwrap_or(false),
        _ => false,
    }
}
