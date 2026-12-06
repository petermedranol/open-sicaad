//! Endpoints públicos y de sesión: config, login, desafío 2FA, logout, recuperación de contraseña.

use laravel::auth::Auth;
use laravel::db;
use laravel::hash;
use laravel::http::NoContent;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::{Value, json};

use crate::auth::audit::{self, AuthEventKind, Ctx};
use crate::auth::crypto::{constant_time_eq, hmac_hex, normalize_email, sha256_hex};
use crate::auth::throttle::{self, now_secs, ts};
use crate::auth::twofactor::Method;
use crate::auth::{AuthUser, captcha, password, sessions, twofactor, users};
use crate::config::{self, auth_security::PASSWORD_MIN};
use crate::http::support;
use crate::jobs::SendPasswordReset;

pub async fn csrf_cookie() -> NoContent {
    // El middleware de CSRF ya deja la cookie XSRF-TOKEN en toda respuesta del grupo web.
    NoContent
}

pub async fn config() -> laravel::Result<Json<Value>> {
    let cfg = config::auth_security();
    let branding = branding().await?;
    Ok(Json(json!({
        "captcha": { "driver": captcha::driver(), "site_key": if captcha::enabled() { cfg.captcha_site_key.clone() } else { None } },
        "password_min": PASSWORD_MIN,
        "branding": branding,
    })))
}

async fn branding() -> laravel::Result<Value> {
    let Some(slug) = config::auth_security()
        .branding_institution_slug
        .filter(|slug| !slug.is_empty())
    else {
        return Ok(json!({ "institution_name": null, "logo_url": null }));
    };
    let row = db::query!("SELECT name, logo_path FROM institutions WHERE slug = {slug} AND is_active")
        .select_one()
        .await?;
    Ok(match row {
        Some(row) => {
            let name: String = row.try_get("name")?;
            let logo: Option<String> = row.try_get("logo_path")?;
            json!({ "institution_name": name, "logo_url": logo.map(|_| "/api/branding/logo") })
        }
        None => json!({ "institution_name": null, "logo_url": null }),
    })
}

/// Logo de la institución de marca (nunca rutas arbitrarias). 404 si no hay.
pub async fn logo() -> laravel::Result<Response> {
    let Some(slug) = config::auth_security()
        .branding_institution_slug
        .filter(|slug| !slug.is_empty())
    else {
        return Err(laravel::abort(404));
    };
    let path = db::query!("SELECT logo_path FROM institutions WHERE slug = {slug} AND is_active")
        .scalar::<Option<String>>()
        .await?
        .flatten()
        .or_abort(404)?;
    // Solo nombres de archivo planos dentro del directorio de logos.
    if path.contains("..") || path.starts_with('/') || path.contains('\\') {
        return Err(laravel::abort(404));
    }
    let content_type = match path.rsplit('.').next().map(str::to_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => return Err(laravel::abort(404)),
    };
    let bytes = laravel::storage::disk("local")?
        .get(&format!("branding/{path}"))
        .await
        .map_err(|_| laravel::abort(404))?;
    Ok(bytes
        .into_response()
        .with_header("content-type", content_type)
        .with_header("cache-control", "private, max-age=3600")
        .with_header(
            "content-security-policy",
            "default-src 'none'; style-src 'unsafe-inline'; sandbox",
        )
        .with_header("x-content-type-options", "nosniff"))
}

#[laravel::input]
struct LoginInput {
    email: Option<String>,
    password: Option<String>,
    captcha_token: Option<String>,
}

pub async fn login(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let input: LoginInput = request.parse()?;
    let email = normalize_email(input.email.as_deref().unwrap_or(""));
    let password_in = input.password.unwrap_or_default();
    let ip = request.ip().to_string();
    let ctx = Ctx::of(&request);

    // 1. Bloqueo duro por IP (429) antes de tocar credenciales.
    if let Some(retry) = throttle::ip_block(&ip).await? {
        return Ok(support::too_many(retry));
    }

    // 2. Captcha (si hay driver): antes de tocar credenciales.
    if captcha::enabled() && !captcha::verify(input.captcha_token.as_deref(), &ip).await {
        audit::record(
            AuthEventKind::CaptchaFailed,
            None,
            Some(&email),
            &ctx,
            json!({ "driver": captcha::driver() }),
        )
        .await;
        return Ok(support::error(
            422,
            json!({ "message": "Completa la verificación.", "captcha_required": true }),
        ));
    }

    // 3. Presión sobre la cuenta: demora fija igual con contraseña buena o mala.
    let pressure = throttle::account_pressure(&email).await?;
    if pressure.delay_ms > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(pressure.delay_ms)).await;
    }

    // 4. Verificación con coste y ruta uniformes: hash señuelo si no hay usuario usable.
    let user = users::find_by_email(&email).await?;
    let usable = user.as_ref().filter(|user| user.is_active);
    let matches = password::verify(&email, &password_in, usable.and_then(|user| user.password.as_ref())).await;
    let pair_locked = throttle::pair_locked(&email, &ip).await?;

    let Some(user) = usable.filter(|_| matches && !pair_locked) else {
        let reason = match (user.is_some(), usable.is_some(), matches, pair_locked) {
            (false, ..) => "unknown_user",
            (_, false, ..) => "inactive",
            (_, _, _, true) => "locked",
            _ => "bad_password",
        };
        let user_id = user.as_ref().map(|u| u.id);
        for lockout in throttle::record_failure(&email, &ip).await? {
            audit::record(
                AuthEventKind::Lockout,
                user_id,
                Some(&email),
                &ctx,
                json!({ "scope": lockout.scope, "locked_minutes": lockout.minutes }),
            )
            .await;
        }
        audit::record(
            AuthEventKind::LoginFailed,
            user_id,
            Some(&email),
            &ctx,
            json!({ "reason": reason }),
        )
        .await;
        return Ok(support::invalid_credentials());
    };

    // 5. Con 2FA: la sesión previa deja de estar autenticada (se invalida) y queda un desafío pendiente
    //    consumible de forma atómica. Los contadores de login NO se limpian: solo al completar el desafío.
    if user.two_factor_enabled() {
        session.invalidate()?;
        sessions::create_challenge(
            &session,
            user.id,
            user.auth_version,
            config::auth_security().challenge_ttl_seconds,
        )
        .await?;
        return Ok(Json(json!({ "two_factor_required": true })).into_response());
    }

    complete_login(&auth, &session, user, &ctx, false).await?;
    Ok(Json(json!({ "two_factor_required": false, "user": support::user_json(user) })).into_response())
}

/// Autentica la sesión: `login` regenera el id (spec 01 #4), se sella con `auth_version` y se limpian
/// los contadores de login de la cuenta (solo aquí, con la autenticación completa).
async fn complete_login(
    auth: &Auth<AuthUser>,
    session: &Session,
    user: &AuthUser,
    ctx: &Ctx,
    two_factor: bool,
) -> laravel::Result<()> {
    auth.login(user).await?;
    sessions::stamp(session, user.auth_version);
    if two_factor {
        sessions::mark_two_factor_passed(session);
    }
    throttle::clear_success(&normalize_email(&user.email)).await?;
    let (id, now, ip) = (user.id, ts(now_secs()), ctx.ip.clone());
    db::query!("UPDATE users SET last_login_at = {now}, last_login_ip = {ip} WHERE id = {id}")
        .update()
        .await?;
    audit::record(
        AuthEventKind::LoginSucceeded,
        Some(user.id),
        Some(&user.email),
        ctx,
        json!({ "two_factor": two_factor }),
    )
    .await;
    Ok(())
}

#[laravel::input]
struct ChallengeInput {
    code: Option<String>,
    recovery_code: Option<String>,
}

fn challenge_expired() -> Response {
    support::error(
        410,
        json!({ "message": "El desafío expiró. Inicia sesión de nuevo.", "code": "challenge_expired" }),
    )
}

enum ChallengeOutcome {
    Expired,
    Invalid,
    Done(Method),
}

pub async fn two_factor_challenge(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let input: ChallengeInput = request.parse()?;
    let ctx = Ctx::of(&request);
    let cfg = config::auth_security();
    let ip = request.ip().to_string();

    let Some(challenge_id) = sessions::challenge_id(&session) else {
        return Ok(challenge_expired());
    };
    // El desafío caduca y se consume una sola vez; la fuente de verdad es la base.
    let Some(challenge) = sessions::load_challenge(&challenge_id).await? else {
        sessions::forget_challenge(&session);
        return Ok(challenge_expired());
    };
    let user = match users::find(challenge.user_id).await? {
        Some(user)
            if challenge.expires_at > now_secs()
                && user.is_active
                && user.auth_version == challenge.auth_version
                && user.two_factor_enabled() =>
        {
            user
        }
        _ => {
            sessions::delete_challenge(&challenge_id).await?;
            sessions::forget_challenge(&session);
            return Ok(challenge_expired());
        }
    };

    // Límite por usuario: el intento se RESERVA de forma atómica antes de verificar el código.
    if throttle::challenge_reserve(user.id).await? > cfg.challenge_max_attempts {
        sessions::delete_challenge(&challenge_id).await?;
        sessions::forget_challenge(&session);
        throttle::count_pair_failure(&user.email, &ip).await?;
        audit::record(
            AuthEventKind::TwoFactorChallengeFailed,
            Some(user.id),
            Some(&user.email),
            &ctx,
            json!({ "reason": "attempts_exceeded" }),
        )
        .await;
        return Ok(support::message(422, "Código inválido"));
    }

    let code = input
        .code
        .clone()
        .filter(|c| !c.is_empty())
        .or(input.recovery_code.clone())
        .unwrap_or_default();
    let attempted = if input.code.as_deref().is_some_and(|c| !c.is_empty()) {
        "totp"
    } else if input.recovery_code.is_some() {
        "recovery"
    } else {
        "none"
    };

    // Usuario bloqueado + desafío bloqueado + consumo del código + consumo del desafío: una sola transacción.
    let outcome = db::transaction(async |_| -> laravel::Result<ChallengeOutcome> {
        let Some(locked) = users::lock_current(&user, false).await? else {
            return Ok(ChallengeOutcome::Expired);
        };
        if !locked.two_factor_enabled() || !sessions::lock_challenge(&challenge_id).await? {
            return Ok(ChallengeOutcome::Expired);
        }
        let Some(method) = twofactor::verify_any(&locked, &code).await? else {
            return Ok(ChallengeOutcome::Invalid);
        };
        sessions::delete_challenge(&challenge_id).await?;
        Ok(ChallengeOutcome::Done(method))
    })
    .await?;

    match outcome {
        ChallengeOutcome::Expired => {
            sessions::forget_challenge(&session);
            Ok(challenge_expired())
        }
        ChallengeOutcome::Invalid => {
            throttle::count_pair_failure(&user.email, &ip).await?;
            audit::record(
                AuthEventKind::TwoFactorChallengeFailed,
                Some(user.id),
                Some(&user.email),
                &ctx,
                json!({ "method": attempted, "reason": "invalid_code" }),
            )
            .await;
            Ok(support::message(422, "Código inválido"))
        }
        ChallengeOutcome::Done(method) => {
            sessions::forget_challenge(&session);
            throttle::challenge_clear(user.id).await?;
            twofactor::audit_recovery(&user, Some(method), &ctx).await;
            audit::record(
                AuthEventKind::TwoFactorChallengePassed,
                Some(user.id),
                Some(&user.email),
                &ctx,
                json!({ "method": if method == Method::Recovery { "recovery" } else { "totp" } }),
            )
            .await;
            complete_login(&auth, &session, &user, &ctx, true).await?;
            Ok(Json(json!({ "user": support::user_json(&user) })).into_response())
        }
    }
}

pub async fn logout(session: Session, auth: Auth<AuthUser>, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?;
    // `invalidate` + nuevo token CSRF; el driver destruye la sesión anterior.
    session.invalidate()?;
    audit::record(
        AuthEventKind::Logout,
        user.as_ref().map(|u| u.id),
        user.as_ref().map(|u| u.email.as_str()),
        &Ctx::of(&request),
        json!({}),
    )
    .await;
    Ok(NoContent.into_response())
}

pub async fn verify() -> NoContent {
    NoContent
}

#[laravel::input]
struct ForgotInput {
    email: Option<String>,
    captcha_token: Option<String>,
}

const FORGOT_MESSAGE: &str = "Si el correo existe, recibirás un enlace para restablecer tu contraseña.";

pub async fn forgot_password(request: Request) -> laravel::Result<Response> {
    let input: ForgotInput = request.parse()?;
    let email = normalize_email(input.email.as_deref().unwrap_or(""));
    let ip = request.ip().to_string();

    // Captcha antes de tocar nada.
    if captcha::enabled() && !captcha::verify(input.captcha_token.as_deref(), &ip).await {
        return Ok(support::error(
            422,
            json!({ "message": "Completa la verificación.", "captcha_required": true }),
        ));
    }

    // 3/min por correo+IP y 20/h por IP (spec 01 #10).
    let pair = format!("forgot:{}", hmac_hex("forgot", &format!("{email}|{ip}")));
    let by_ip = format!("forgot-ip:{}", hmac_hex("forgot", &ip));
    for (key, limit) in [(pair, Limit::per_minute(3)), (by_ip, Limit::per_hour(20))] {
        if let Err(limited) = rate_limit::attempt(&key, limit).await? {
            return Ok(support::too_many(limited.retry_after().as_secs() as i64));
        }
    }

    // Siempre se encola el mismo trabajo, exista o no la cuenta: la latencia no revela nada.
    SendPasswordReset { email: email.clone() }.dispatch().await?;
    audit::record(
        AuthEventKind::PasswordResetRequested,
        None,
        Some(&email),
        &Ctx::of(&request),
        json!({}),
    )
    .await;

    Ok(Json(json!({ "message": FORGOT_MESSAGE })).into_response())
}

#[laravel::input]
struct ResetInput {
    token: Option<String>,
    email: Option<String>,
    password: Option<String>,
    password_confirmation: Option<String>,
}

fn invalid_link() -> Response {
    support::message(422, "Enlace inválido o vencido")
}

/// Comprobación barata (sin bcrypt) de que el token existe, coincide (SHA-256, tiempo constante) y vive.
async fn token_looks_valid(email: &str, token_hash: &str) -> laravel::Result<bool> {
    let ttl = config::auth_security().reset_ttl_minutes * 60;
    let row = db::query!(
        "SELECT t.token_hash, t.created_at FROM password_reset_tokens t JOIN users u ON lower(u.email) = t.email \
         WHERE t.email = {email} AND t.purpose = 'reset' AND u.is_active AND u.deleted_at IS NULL"
    )
    .select_one()
    .await?;
    let Some(row) = row else { return Ok(false) };
    let stored: String = row.try_get("token_hash")?;
    let created: laravel::time::Timestamp = row.try_get("created_at")?;
    Ok(constant_time_eq(&stored, token_hash) && now_secs() - created.as_second() <= ttl)
}

pub async fn reset_password(request: Request) -> laravel::Result<Response> {
    let input: ResetInput = request.parse()?;
    let email = normalize_email(input.email.as_deref().unwrap_or(""));
    let token = input.token.unwrap_or_default();
    let new_password = input.password.unwrap_or_default();
    let ctx = Ctx::of(&request);
    let ip = request.ip().to_string();

    // Límite propio por IP antes de cualquier trabajo caro.
    let key = format!("reset-ip:{}", hmac_hex("reset", &ip));
    for limit in [Limit::per_minute(10), Limit::per_hour(60)] {
        if let Err(limited) = rate_limit::attempt(&format!("{key}:{}", limit_label(&limit)), limit).await? {
            return Ok(support::too_many(limited.retry_after().as_secs() as i64));
        }
    }

    // Token barato primero: un token inventado nunca llega a bcrypt.
    let token_hash = sha256_hex(&token);
    if !token_looks_valid(&email, &token_hash).await? {
        return Ok(invalid_link());
    }

    if input.password_confirmation.as_deref() != Some(new_password.as_str()) {
        return Ok(support::validation("password", "La confirmación no coincide."));
    }
    let errors = password::policy_errors(&new_password).await;
    if !errors.is_empty() {
        return Ok(support::error(422, password::policy_body(errors)));
    }

    let new_hash = hash::make(&new_password).await?;
    let cfg = config::auth_security();

    // Transacción con SELECT ... FOR UPDATE sobre usuario y token; se revalida bajo bloqueo (spec 01 #19).
    let reset_user = db::transaction(async |tx| {
        let user_id = db::query!(tx, "SELECT id FROM users WHERE lower(email) = {email} AND is_active AND deleted_at IS NULL FOR UPDATE")
            .scalar::<i64>()
            .await?;
        let stored = db::query!(tx, "SELECT token_hash, created_at FROM password_reset_tokens WHERE email = {email} AND purpose = 'reset' FOR UPDATE")
            .select_one()
            .await?;
        let (Some(user_id), Some(stored)) = (user_id, stored) else { return Ok(None) };

        let stored_hash: String = stored.try_get("token_hash")?;
        let created_at: laravel::time::Timestamp = stored.try_get("created_at")?;
        let fresh = now_secs() - created_at.as_second() <= cfg.reset_ttl_minutes * 60;
        if !fresh || !constant_time_eq(&stored_hash, &token_hash) {
            return Ok(None);
        }

        let now = ts(now_secs());
        db::query!(tx, "DELETE FROM password_reset_tokens WHERE email = {email}").delete().await?;
        db::query!(tx, "UPDATE users SET password = {new_hash}, password_changed_at = {now}, updated_at = {now}, auth_version = auth_version + 1 WHERE id = {user_id}")
            .update()
            .await?;
        db::query!(tx, "DELETE FROM sessions WHERE user_id = {user_id}").delete().await?;
        db::query!(tx, "DELETE FROM two_factor_challenges WHERE user_id = {user_id}").delete().await?;
        Ok(Some(user_id))
    })
    .await?;

    let Some(user_id) = reset_user else {
        return Ok(invalid_link());
    };
    audit::record(
        AuthEventKind::PasswordResetCompleted,
        Some(user_id),
        Some(&email),
        &ctx,
        json!({}),
    )
    .await;
    Ok(Json(json!({ "message": "Tu contraseña se actualizó. Inicia sesión." })).into_response())
}

fn limit_label(limit: &Limit) -> String {
    format!("{limit:?}")
}
