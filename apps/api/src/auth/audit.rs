//! Auditoría de autenticación (spec 01 #26): un evento, un listener y `meta` con lista blanca por evento.

use laravel::db;
use laravel::event::{Event, listener};
use laravel::http::Request;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthEventKind {
    LoginSucceeded,
    LoginFailed,
    Lockout,
    CaptchaFailed,
    Logout,
    SessionInvalidated,
    SessionRevoked,
    TwoFactorChallengePassed,
    TwoFactorChallengeFailed,
    TwoFactorEnabled,
    TwoFactorDisabled,
    TwoFactorRecoveryUsed,
    TwoFactorRecoveryRegenerated,
    PasswordConfirmed,
    PasswordChanged,
    PasswordResetRequested,
    PasswordResetCompleted,
    UserDeactivated,
}

impl AuthEventKind {
    pub const ALL: [Self; 18] = [
        Self::LoginSucceeded,
        Self::LoginFailed,
        Self::Lockout,
        Self::CaptchaFailed,
        Self::Logout,
        Self::SessionInvalidated,
        Self::SessionRevoked,
        Self::TwoFactorChallengePassed,
        Self::TwoFactorChallengeFailed,
        Self::TwoFactorEnabled,
        Self::TwoFactorDisabled,
        Self::TwoFactorRecoveryUsed,
        Self::TwoFactorRecoveryRegenerated,
        Self::PasswordConfirmed,
        Self::PasswordChanged,
        Self::PasswordResetRequested,
        Self::PasswordResetCompleted,
        Self::UserDeactivated,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LoginSucceeded => "login_succeeded",
            Self::LoginFailed => "login_failed",
            Self::Lockout => "lockout",
            Self::CaptchaFailed => "captcha_failed",
            Self::Logout => "logout",
            Self::SessionInvalidated => "session_invalidated",
            Self::SessionRevoked => "session_revoked",
            Self::TwoFactorChallengePassed => "two_factor_challenge_passed",
            Self::TwoFactorChallengeFailed => "two_factor_challenge_failed",
            Self::TwoFactorEnabled => "two_factor_enabled",
            Self::TwoFactorDisabled => "two_factor_disabled",
            Self::TwoFactorRecoveryUsed => "two_factor_recovery_used",
            Self::TwoFactorRecoveryRegenerated => "two_factor_recovery_regenerated",
            Self::PasswordConfirmed => "password_confirmed",
            Self::PasswordChanged => "password_changed",
            Self::PasswordResetRequested => "password_reset_requested",
            Self::PasswordResetCompleted => "password_reset_completed",
            Self::UserDeactivated => "user_deactivated",
        }
    }

    /// Únicas claves de `meta` que se conservan para cada evento.
    pub fn allowed_meta(self) -> &'static [&'static str] {
        match self {
            Self::LoginSucceeded => &["two_factor"],
            Self::LoginFailed => &["reason"],
            Self::Lockout => &["scope", "locked_minutes"],
            Self::CaptchaFailed => &["driver"],
            Self::SessionInvalidated => &["reason"],
            Self::SessionRevoked => &["scope"],
            Self::TwoFactorChallengePassed => &["method"],
            Self::TwoFactorChallengeFailed => &["method", "reason"],
            Self::UserDeactivated => &["actor_id"],
            _ => &[],
        }
    }
}

#[derive(Event)]
pub struct AuthEventOccurred {
    pub kind: AuthEventKind,
    pub user_id: Option<i64>,
    pub email: Option<String>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub meta: Value,
}

/// IP y navegador de la petición, para el registro.
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

impl Ctx {
    pub fn of(request: &Request) -> Self {
        Self {
            ip: Some(request.ip().to_string()),
            user_agent: request.header("user-agent").map(|ua| ua.chars().take(500).collect()),
        }
    }
}

/// Registra un evento. Un fallo de auditoría se reporta pero no tumba la petición.
pub async fn record(kind: AuthEventKind, user_id: Option<i64>, email: Option<&str>, ctx: &Ctx, meta: Value) {
    let event = AuthEventOccurred {
        kind,
        user_id,
        email: email.map(str::to_owned),
        ip: ctx.ip.clone(),
        user_agent: ctx.user_agent.clone(),
        meta,
    };
    if let Err(error) = event.dispatch().await {
        tracing::error!(event = kind.as_str(), %error, "no se pudo registrar el evento de autenticación");
    }
}

/// Deja solo las claves permitidas y valores escalares cortos.
pub fn sanitize_meta(kind: AuthEventKind, meta: &Value) -> Value {
    let mut clean = Map::new();
    if let Some(object) = meta.as_object() {
        for key in kind.allowed_meta() {
            match object.get(*key) {
                Some(Value::String(text)) => {
                    clean.insert((*key).to_owned(), Value::String(text.chars().take(100).collect()));
                }
                Some(value @ (Value::Number(_) | Value::Bool(_))) => {
                    clean.insert((*key).to_owned(), value.clone());
                }
                _ => {}
            }
        }
    }
    Value::Object(clean)
}

#[listener]
pub async fn record_auth_event(event: Event<AuthEventOccurred>) -> laravel::Result<()> {
    let name = event.kind.as_str();
    let meta = sanitize_meta(event.kind, &event.meta).to_string();
    let (user_id, email, ip, agent) = (
        event.user_id,
        event.email.clone(),
        event.ip.clone(),
        event.user_agent.clone(),
    );
    let now = laravel::now().timestamp();

    db::query!(
        "INSERT INTO auth_events (user_id, email_normalized, event, ip, user_agent, meta, created_at) \
         VALUES ({user_id}, {email}, {name}, {ip}::inet, {agent}, {meta}::jsonb, {now})"
    )
    .insert()
    .await?;

    Ok(())
}
