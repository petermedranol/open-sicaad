//! Respuestas JSON comunes de la API de autenticación.

use laravel::prelude::*;
use serde_json::{Value, json};

use crate::auth::AuthUser;

pub fn error(status: u16, body: Value) -> Response {
    Json(body).into_response().with_status(status)
}

pub fn message(status: u16, text: &str) -> Response {
    error(status, json!({ "message": text }))
}

/// 422 idéntico para todas las ramas fallidas del login (spec 01 #7).
pub fn invalid_credentials() -> Response {
    message(422, "Credenciales inválidas")
}

pub fn unauthenticated() -> Response {
    message(401, "No autenticado")
}

pub fn too_many(retry_after: i64) -> Response {
    message(429, "Demasiados intentos. Intenta de nuevo más tarde.")
        .with_header("retry-after", retry_after.max(1).to_string())
}

pub fn user_json(user: &AuthUser) -> Value {
    json!({ "id": user.id, "name": user.name, "email": user.email })
}

/// 422 de validación con el formato `{ message, errors }`.
pub fn validation(field: &str, text: &str) -> Response {
    error(422, json!({ "message": text, "errors": { field: [text] } }))
}
