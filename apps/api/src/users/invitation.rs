//! Invitaciones (spec 03 reglas 4, 5, 7 y 9). El token vive en `password_reset_tokens` con `purpose =
//! 'invitation'` (un solo token por correo: uno nuevo invalida el anterior); en la base solo queda su SHA-256.

use laravel::db;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::json;

use crate::audit::{self, Record};
use crate::auth::crypto::{constant_time_eq, hmac_hex, normalize_email, sha256_hex};
use crate::auth::password;
use crate::auth::throttle::{now_secs, ts};
use crate::config;
use crate::http::support;

/// ¿Invitación enviada y aún sin aceptar (usuario no eliminado)?
pub async fn is_pending(user_id: i64) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT 1 FROM users WHERE id = {user_id} AND deleted_at IS NULL \
         AND invited_at IS NOT NULL AND invitation_accepted_at IS NULL"
    )
    .select_one()
    .await?
    .is_some())
}

/// Borra cualquier token (invitación o reset) del correo. Dentro de la transacción de quien lo invalida.
pub async fn revoke_tokens(email: &str) -> laravel::Result<()> {
    let email = email.to_lowercase();
    db::query!("DELETE FROM password_reset_tokens WHERE email = {email}")
        .delete()
        .await?;
    Ok(())
}

/// Guarda el hash del token de invitación del correo (reemplaza al anterior).
pub async fn store_token(email: &str, token: &str) -> laravel::Result<()> {
    let (email, hash, now) = (email.to_lowercase(), sha256_hex(token), ts(now_secs()));
    db::query!(
        "INSERT INTO password_reset_tokens (email, token_hash, created_at, purpose) \
         VALUES ({email}, {hash}, {now}, 'invitation') \
         ON CONFLICT (email) DO UPDATE SET token_hash = EXCLUDED.token_hash, created_at = EXCLUDED.created_at, \
            purpose = 'invitation'"
    )
    .update()
    .await?;
    Ok(())
}

fn invalid_link() -> Response {
    support::message(422, "Enlace inválido o vencido")
}

fn fresh(created_secs: i64) -> bool {
    now_secs() - created_secs <= config::auth_security().invitation_ttl_hours * 3600
}

/// Comprobación barata (sin bcrypt): el token existe, es de invitación, coincide y vive; la cuenta sigue
/// activa, sin eliminar y sin aceptar. Un token inventado nunca llega a bcrypt.
async fn looks_valid(email: &str, token_hash: &str) -> laravel::Result<bool> {
    let row = db::query!(
        "SELECT t.token_hash, t.created_at FROM password_reset_tokens t JOIN users u ON lower(u.email) = t.email \
         WHERE t.email = {email} AND t.purpose = 'invitation' AND u.is_active AND u.deleted_at IS NULL \
           AND u.invited_at IS NOT NULL AND u.invitation_accepted_at IS NULL"
    )
    .select_one()
    .await?;
    let Some(row) = row else { return Ok(false) };
    let stored: String = row.try_get("token_hash")?;
    let created: laravel::time::Timestamp = row.try_get("created_at")?;
    Ok(constant_time_eq(&stored, token_hash) && fresh(created.as_second()))
}

pub struct Acceptance {
    pub token: String,
    pub email: String,
    pub password: String,
    pub confirmation: Option<String>,
}

/// `POST /api/auth/accept-invitation`: mismas garantías que el reset (límite por IP, token de un solo uso,
/// transacción con `FOR UPDATE` revalidando, política de contraseña, respuesta genérica, auditoría).
pub async fn accept(input: Acceptance, ip: &str) -> laravel::Result<Response> {
    let email = normalize_email(&input.email);
    let key = format!("invite-ip:{}", hmac_hex("invite", ip));
    for (label, limit) in [("m", Limit::per_minute(10)), ("h", Limit::per_hour(60))] {
        if let Err(limited) = rate_limit::attempt(&format!("{key}:{label}"), limit).await? {
            return Ok(support::too_many(limited.retry_after().as_secs() as i64));
        }
    }
    let token_hash = sha256_hex(&input.token);
    if !looks_valid(&email, &token_hash).await? {
        return Ok(invalid_link());
    }
    if input.confirmation.as_deref() != Some(input.password.as_str()) {
        return Ok(support::validation("password", "La confirmación no coincide."));
    }
    let errors = password::policy_errors(&input.password).await;
    if !errors.is_empty() {
        return Ok(support::error(422, password::policy_body(errors)));
    }
    let new_hash = laravel::hash::make(&input.password).await?;

    // Bajo bloqueo (usuario y token) se revalida todo: dos aceptaciones simultáneas -> solo una gana.
    let accepted = db::transaction(async |tx| {
        let user = db::query!(
            tx,
            "SELECT id, institution_id, campus_id FROM users WHERE lower(email) = {email} AND is_active \
             AND deleted_at IS NULL AND invited_at IS NOT NULL AND invitation_accepted_at IS NULL FOR UPDATE"
        )
        .select_one()
        .await?;
        let stored = db::query!(
            tx,
            "SELECT token_hash, created_at FROM password_reset_tokens WHERE email = {email} \
             AND purpose = 'invitation' FOR UPDATE"
        )
        .select_one()
        .await?;
        let (Some(user), Some(stored)) = (user, stored) else {
            return Ok(None);
        };
        let stored_hash: String = stored.try_get("token_hash")?;
        let created_at: laravel::time::Timestamp = stored.try_get("created_at")?;
        if !fresh(created_at.as_second()) || !constant_time_eq(&stored_hash, &token_hash) {
            return Ok(None);
        }
        let (user_id, institution_id, campus_id): (i64, i64, Option<i64>) = (
            user.try_get("id")?,
            user.try_get("institution_id")?,
            user.try_get("campus_id")?,
        );
        let now = ts(now_secs());
        db::query!(tx, "DELETE FROM password_reset_tokens WHERE email = {email}")
            .delete()
            .await?;
        db::query!(
            tx,
            "UPDATE users SET password = {new_hash}, password_changed_at = {now}, invitation_accepted_at = {now}, \
             updated_at = {now}, auth_version = auth_version + 1 WHERE id = {user_id}"
        )
        .update()
        .await?;
        db::query!(tx, "DELETE FROM sessions WHERE user_id = {user_id}")
            .delete()
            .await?;
        db::query!(tx, "DELETE FROM two_factor_challenges WHERE user_id = {user_id}")
            .delete()
            .await?;
        let scope = json!({ "institution_id": institution_id, "campus_id": campus_id });
        audit::record(Record {
            actor: Some(user_id),
            entity_type: "user",
            entity_id: user_id,
            action: "invitation_accepted",
            before: &scope,
            after: &scope,
            fields: &[],
            meta: serde_json::Value::Null,
            ip: Some(ip),
        })
        .await?;
        Ok(Some(user_id))
    })
    .await?;
    if accepted.is_none() {
        return Ok(invalid_link());
    }
    Ok(Json(json!({ "message": "Tu contraseña quedó definida. Inicia sesión." })).into_response())
}
