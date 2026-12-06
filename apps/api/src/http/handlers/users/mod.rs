//! HTTP de usuarios (docs/users/03): un handler por acción, agrupados por tema. Solo traducen HTTP <->
//! `crate::users` (la lógica, la validación y `can` viven allí). La traducción de fallos está AQUÍ, una vez.

mod accept_invitation;
mod credentials;
mod lifecycle;
mod options;
mod read;
mod write;

pub use accept_invitation::accept_invitation;
pub use credentials::{password_reset, resend_invitation, revoke_sessions};
pub use lifecycle::{deactivate, destroy, reactivate, restore};
pub use options::{campuses, institutions};
pub use read::{index, show};
pub use write::{store, update};

use laravel::http::NoContent;
use laravel::prelude::*;
use serde_json::json;

use crate::auth::AuthUser;
use crate::auth::access;
use crate::auth::accounts::{Actor, Outcome};
use crate::http::support;
use crate::users::{Failure, view};

/// Actor de la petición (la sesión lleva su `auth_version` y el 2FA para revalidarlos bajo bloqueo).
fn actor<'a>(user: &AuthUser, session: &Session, ip: &'a str) -> Actor<'a> {
    Actor::from_session(user, session, Some(ip))
}

/// `{ user: UserRow }` con `can` calculado para el actor; 404 si el registro ya no existe.
async fn present(actor_id: i64, id: i64, status: u16) -> laravel::Result<Response> {
    let context = access::current(actor_id).await?;
    let Some(record) = view::fetch(id).await? else {
        return Ok(not_found());
    };
    Ok(Json(json!({ "user": record.json(&context) }))
        .into_response()
        .with_status(status))
}

fn not_found() -> Response {
    support::message(404, "No encontrado.")
}

fn no_content() -> Response {
    NoContent.into_response()
}

/// Traducción ÚNICA de `Failure` a HTTP (contrato de la spec 03).
fn failure(failure: Failure) -> Response {
    match failure {
        Failure::Access(Outcome::NotFound) => not_found(),
        Failure::Access(Outcome::Forbidden) => support::error(
            403,
            json!({ "message": "No tienes el nivel necesario para esta acción.", "code": "insufficient_level" }),
        ),
        Failure::Access(Outcome::SelfAction) => support::error(
            403,
            json!({ "message": "No puedes hacerlo sobre tu propia cuenta desde aquí.", "code": "self_action" }),
        ),
        Failure::Access(Outcome::LastEffectiveAdmin) => support::error(
            409,
            json!({ "message": "Es el último administrador de plataforma activo.", "code": "last_platform_admin" }),
        ),
        Failure::Access(Outcome::Busy) => {
            support::message(503, "El sistema está ocupado. Intenta de nuevo.").with_header("retry-after", "1")
        }
        Failure::Access(Outcome::Invalid) => support::message(422, "Datos no válidos."),
        Failure::Access(Outcome::Done) => support::message(500, "Error inesperado."),
        Failure::Invalid(errors) => {
            let mut fields = serde_json::Map::new();
            for (field, message) in &errors {
                if let Some(list) = fields.entry(field.clone()).or_insert_with(|| json!([])).as_array_mut() {
                    list.push(json!(message));
                }
            }
            let message = errors
                .first()
                .map_or("Datos no válidos.", |(_, message)| message.as_str());
            support::error(422, json!({ "message": message, "errors": fields }))
        }
        Failure::Conflict(code) => support::error(409, json!({ "message": conflict_message(code), "code": code })),
    }
}

fn conflict_message(code: &str) -> &'static str {
    match code {
        "invitation_not_pending" => "La invitación ya no está pendiente.",
        "invitation_pending" => "La persona aún no acepta su invitación.",
        "user_inactive" => "El usuario está inactivo.",
        "email_taken" => "El correo ya lo usa otro usuario.",
        _ => "Conflicto.",
    }
}
