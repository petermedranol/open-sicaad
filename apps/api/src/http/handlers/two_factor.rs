//! Enrolamiento, reemplazo y baja del 2FA, y regeneración de códigos de respaldo (spec 01 #12-#13).
//!
//! Toda operación corre en UNA transacción con la fila del usuario bloqueada (`FOR UPDATE`) y revalidada
//! (activo, misma `auth_version`, mismo hash): el consumo del código, el cambio de 2FA y la revocación de
//! sesiones se confirman juntos o no se confirman.

use laravel::auth::Auth;
use laravel::db;
use laravel::http::NoContent;
use laravel::prelude::*;
use serde_json::json;

use super::me::sensitive_limit;
use crate::auth::audit::{self, AuthEventKind, Ctx};
use crate::auth::throttle::{now_secs, ts};
use crate::auth::twofactor::Method;
use crate::auth::{AuthUser, sessions, twofactor, users};
use crate::config;
use crate::http::support;

#[laravel::input]
struct EnableInput {
    password: Option<String>,
    code: Option<String>,
}

#[laravel::input]
struct CodeInput {
    code: Option<String>,
}

#[laravel::input]
struct PasswordCodeInput {
    password: Option<String>,
    code: Option<String>,
}

/// Resultado de una operación transaccional.
enum Outcome<T> {
    /// La fila ya no es la validada (reset, cambio o desactivación concurrentes).
    Stale,
    /// Código inválido.
    BadCode,
    Done(T),
}

fn bad_code() -> Response {
    support::validation("code", "Código inválido")
}

async fn check_password(user: &AuthUser, password: Option<&str>) -> bool {
    user.check_password(password.unwrap_or("")).await
}

/// Genera el secreto pendiente (queda en la sesión, no en `users`) y devuelve QR + clave.
pub async fn enable(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    let minutes = config::auth_security().password_confirm_minutes;
    if !sessions::password_confirmed_within(&session, minutes) {
        return Ok(support::error(
            423,
            json!({ "message": "Confirma tu contraseña.", "code": "password_confirmation_required" }),
        ));
    }
    if user.two_factor_enabled() {
        // Reemplazo: exige contraseña y un código vigente (que se consume bajo bloqueo).
        let input: EnableInput = request.parse()?;
        if !check_password(&user, input.password.as_deref()).await {
            return Ok(support::validation("password", "La contraseña es incorrecta."));
        }
        let code = input.code.unwrap_or_default();
        let outcome = db::transaction(async |_| -> laravel::Result<Outcome<Option<Method>>> {
            let Some(locked) = users::lock_current(&user, true).await? else {
                return Ok(Outcome::Stale);
            };
            Ok(match twofactor::verify_any(&locked, &code).await? {
                Some(method) => Outcome::Done(Some(method)),
                None => Outcome::BadCode,
            })
        })
        .await?;
        match outcome {
            Outcome::Stale => return Ok(support::unauthenticated()),
            Outcome::BadCode => return Ok(bad_code()),
            Outcome::Done(method) => twofactor::audit_recovery(&user, method, &Ctx::of(&request)).await,
        }
    }
    let (secret, qr_svg) = twofactor::new_secret(&user.email)?;
    sessions::put_pending_secret(&session, &secret);
    Ok(Json(json!({ "qr_svg": qr_svg, "secret": secret })).into_response())
}

/// Confirma con un código válido: pasa el secreto a `users` y entrega los códigos de respaldo (una vez).
pub async fn confirm(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    let input: CodeInput = request.parse()?;
    let Some(secret) = sessions::pending_secret(&session) else {
        return Ok(support::validation("code", "No hay un enrolamiento pendiente."));
    };
    let Some(step) = twofactor::matching_step(&secret, input.code.as_deref().unwrap_or(""))? else {
        return Ok(bad_code());
    };

    let encrypted = twofactor::encrypt_secret(&secret)?;
    let codes = twofactor::generate_recovery_codes();
    let (id, now, current_id) = (user.id, ts(now_secs()), session.id());
    let outcome = db::transaction(async |_| -> laravel::Result<Outcome<i32>> {
        if users::lock_current(&user, true).await?.is_none() {
            return Ok(Outcome::Stale);
        }
        db::query!(
            "UPDATE users SET two_factor_secret = {encrypted}, two_factor_confirmed_at = {now}, two_factor_last_step = {step}, updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await?;
        twofactor::store_recovery_codes(id, &codes).await?;
        let version = users::bump_auth_version(id).await?;
        sessions::destroy_others(id, &current_id).await?;
        sessions::delete_challenges_for(id).await?;
        Ok(Outcome::Done(version))
    })
    .await?;
    let Outcome::Done(version) = outcome else {
        return Ok(support::unauthenticated());
    };

    sessions::forget_pending_secret(&session);
    sessions::stamp(&session, version);
    sessions::mark_two_factor_passed(&session);
    audit::record(
        AuthEventKind::TwoFactorEnabled,
        Some(user.id),
        Some(&user.email),
        &Ctx::of(&request),
        json!({}),
    )
    .await;
    Ok(Json(json!({ "recovery_codes": codes })).into_response())
}

/// Regenera los códigos de respaldo (contraseña + código vigente).
pub async fn recovery_codes(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    if !user.two_factor_enabled() {
        return Ok(support::message(422, "El segundo factor no está activo."));
    }
    let input: PasswordCodeInput = request.parse()?;
    if !check_password(&user, input.password.as_deref()).await {
        return Ok(support::validation("password", "La contraseña es incorrecta."));
    }
    let code = input.code.unwrap_or_default();
    let codes = twofactor::generate_recovery_codes();
    let (id, current_id) = (user.id, session.id());
    let outcome = db::transaction(async |_| -> laravel::Result<Outcome<(i32, Option<Method>)>> {
        let Some(locked) = users::lock_current(&user, true).await? else {
            return Ok(Outcome::Stale);
        };
        let Some(method) = twofactor::verify_any(&locked, &code).await? else {
            return Ok(Outcome::BadCode);
        };
        twofactor::store_recovery_codes(id, &codes).await?;
        let version = users::bump_auth_version(id).await?;
        sessions::destroy_others(id, &current_id).await?;
        sessions::delete_challenges_for(id).await?;
        Ok(Outcome::Done((version, Some(method))))
    })
    .await?;
    let (version, method) = match outcome {
        Outcome::Stale => return Ok(support::unauthenticated()),
        Outcome::BadCode => return Ok(bad_code()),
        Outcome::Done(done) => done,
    };
    let ctx = Ctx::of(&request);
    sessions::stamp(&session, version);
    twofactor::audit_recovery(&user, method, &ctx).await;
    audit::record(
        AuthEventKind::TwoFactorRecoveryRegenerated,
        Some(user.id),
        Some(&user.email),
        &ctx,
        json!({}),
    )
    .await;
    Ok(Json(json!({ "recovery_codes": codes })).into_response())
}

/// Desactiva el 2FA (contraseña + código vigente).
pub async fn disable(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    if let Some(limited) = sensitive_limit(user.id).await? {
        return Ok(limited);
    }
    if !user.two_factor_enabled() {
        return Ok(support::message(422, "El segundo factor no está activo."));
    }
    let input: PasswordCodeInput = request.parse()?;
    if !check_password(&user, input.password.as_deref()).await {
        return Ok(support::validation("password", "La contraseña es incorrecta."));
    }
    let code = input.code.unwrap_or_default();
    let (id, now, current_id) = (user.id, ts(now_secs()), session.id());
    let outcome = db::transaction(async |_| -> laravel::Result<Outcome<(i32, Option<Method>)>> {
        let Some(locked) = users::lock_current(&user, true).await? else { return Ok(Outcome::Stale) };
        let Some(method) = twofactor::verify_any(&locked, &code).await? else { return Ok(Outcome::BadCode) };
        db::query!("UPDATE users SET two_factor_secret = NULL, two_factor_confirmed_at = NULL, two_factor_last_step = NULL, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        twofactor::store_recovery_codes(id, &[]).await?;
        let version = users::bump_auth_version(id).await?;
        sessions::destroy_others(id, &current_id).await?;
        sessions::delete_challenges_for(id).await?;
        Ok(Outcome::Done((version, Some(method))))
    })
    .await?;
    let (version, method) = match outcome {
        Outcome::Stale => return Ok(support::unauthenticated()),
        Outcome::BadCode => return Ok(bad_code()),
        Outcome::Done(done) => done,
    };
    let ctx = Ctx::of(&request);
    sessions::clear_two_factor_passed(&session);
    sessions::stamp(&session, version);
    twofactor::audit_recovery(&user, method, &ctx).await;
    audit::record(
        AuthEventKind::TwoFactorDisabled,
        Some(user.id),
        Some(&user.email),
        &ctx,
        json!({}),
    )
    .await;
    Ok(NoContent.into_response())
}
