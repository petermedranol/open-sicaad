use laravel::auth::Auth;
use laravel::http::MiddlewareGroup;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;
use serde_json::json;

use crate::auth::audit::{self, AuthEventKind, Ctx};
use crate::auth::{AuthUser, access, sessions};
use crate::config;
use crate::http::support;

/// Grupo de rutas "self": autenticado + activo + sesión vigente.
pub fn authenticated() -> MiddlewareGroup {
    MiddlewareGroup::new()
        .with(ensure_authenticated)
        .with(ensure_user_is_active)
        .with(ensure_session_is_current)
}

/// Grupo de rutas protegidas: lo anterior + 2FA obligatorio según las concesiones (regla 5).
pub fn protected() -> MiddlewareGroup {
    authenticated().with(ensure_two_factor_satisfied)
}

/// 401 JSON si no hay usuario autenticado (nunca redirige).
#[middleware]
pub async fn ensure_authenticated(auth: Auth<AuthUser>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(support::unauthenticated());
    }
    Ok(next.run(request).await)
}

/// Usuario inactivo: 401 y borra la sesión (spec 01 #21). Red de seguridad: un usuario reactivado
/// conserva solo las sesiones de su `auth_version` actual.
#[middleware]
pub async fn ensure_user_is_active(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let user = auth.user().await?;
    let stamped = sessions::stamped_version(&session);
    match user {
        Some(user) if user.is_active && stamped == Some(user.auth_version) => Ok(next.run(request).await),
        other => {
            if let Some(user) = other {
                let ctx = Ctx::of(&request);
                audit::record(
                    AuthEventKind::SessionInvalidated,
                    Some(user.id),
                    Some(&user.email),
                    &ctx,
                    json!({ "reason": "auth_version" }),
                )
                .await;
                if !user.is_active {
                    sessions::destroy_all(user.id).await?;
                }
            }
            session.invalidate()?;
            Ok(support::unauthenticated())
        }
    }
}

/// Invalida la sesión si su `auth_version` ya no coincide con la del usuario.
#[middleware]
pub async fn ensure_session_is_current(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(support::unauthenticated());
    };
    if sessions::stamped_version(&session) != Some(user.auth_version) {
        let ctx = Ctx::of(&request);
        audit::record(
            AuthEventKind::SessionInvalidated,
            Some(user.id),
            Some(&user.email),
            &ctx,
            json!({ "reason": "auth_version" }),
        )
        .await;
        session.invalidate()?;
        return Ok(support::unauthenticated());
    }
    Ok(next.run(request).await)
}

/// 2FA obligatorio (D15, reglas 5 y 17): platform_admin siempre, o `TWO_FACTOR_REQUIRED`, sobre las concesiones
/// persistidas (aunque el menú esté inactivo). Sin 2FA confirmado o sin 2FA en esta sesión, solo pasan las
/// rutas self (que no usan este middleware). Un error al consultar = exigir (denegar).
#[middleware]
pub async fn ensure_two_factor_satisfied(
    auth: Auth<AuthUser>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(support::unauthenticated());
    };
    // Un error al cargar el acceso = denegar SIEMPRE, también con el 2FA ya satisfecho (regla 17).
    let Ok(context) = access::current(user.id).await else {
        return Ok(support::message(403, "No tienes acceso a este recurso."));
    };
    let required = context.two_factor_required(&config::auth_security().two_factor_required);
    if required && (!user.two_factor_enabled() || !sessions::two_factor_passed(&session)) {
        return Ok(support::error(
            403,
            json!({ "message": "Se requiere verificación en dos pasos.", "code": "two_factor_required" }),
        ));
    }
    Ok(next.run(request).await)
}

/// `menu.access:<menu_key>[,<min_level>]` (regla 2). Rechaza por defecto; sin bypass por rol global.
#[middleware]
pub async fn menu_access(
    auth: Auth<AuthUser>,
    request: Request,
    next: Next,
    rule: (&'static str, &'static str),
) -> laravel::Result<Response> {
    let allowed = match auth.user().await {
        Ok(Some(user)) => match access::current(user.id).await {
            Ok(context) => context.allows(rule.0, rule.1),
            Err(_) => false,
        },
        _ => false,
    };
    if !allowed {
        return Ok(support::message(403, "No tienes acceso a este recurso."));
    }
    Ok(next.run(request).await)
}
