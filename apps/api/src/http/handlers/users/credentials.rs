//! Invitación, restablecimiento y cierre de sesiones.

use laravel::auth::Auth;
use laravel::prelude::*;

use super::{actor, failure, no_content};
use crate::auth::AuthUser;
use crate::users::commands;

/// `POST /api/users/{id}/invitation` -> 204
pub async fn resend_invitation(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::resend_invitation(actor(&user, &session, &ip), id).await? {
        Ok(()) => Ok(no_content()),
        Err(fail) => Ok(failure(fail)),
    }
}

/// `POST /api/users/{id}/password-reset` -> 204
pub async fn password_reset(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::send_password_reset(actor(&user, &session, &ip), id).await? {
        Ok(()) => Ok(no_content()),
        Err(fail) => Ok(failure(fail)),
    }
}

/// `DELETE /api/users/{id}/sessions` -> 204
pub async fn revoke_sessions(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::revoke_sessions(actor(&user, &session, &ip), id).await? {
        Ok(()) => Ok(no_content()),
        Err(fail) => Ok(failure(fail)),
    }
}
