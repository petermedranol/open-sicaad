//! Desactivar, reactivar, eliminar y restaurar.

use laravel::auth::Auth;
use laravel::prelude::*;

use super::{actor, failure, no_content, present};
use crate::auth::AuthUser;
use crate::users::commands;

/// `POST /api/users/{id}/deactivate` -> `{ user }`
pub async fn deactivate(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::set_active(actor(&user, &session, &ip), id, false).await? {
        Ok(()) => present(user.id, id, 200).await,
        Err(fail) => Ok(failure(fail)),
    }
}

/// `POST /api/users/{id}/reactivate` -> `{ user }`
pub async fn reactivate(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::set_active(actor(&user, &session, &ip), id, true).await? {
        Ok(()) => present(user.id, id, 200).await,
        Err(fail) => Ok(failure(fail)),
    }
}

/// `DELETE /api/users/{id}` -> 204 (eliminación lógica)
pub async fn destroy(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::delete(actor(&user, &session, &ip), id).await? {
        Ok(()) => Ok(no_content()),
        Err(fail) => Ok(failure(fail)),
    }
}

/// `POST /api/users/{id}/restore` -> `{ user }` (queda desactivado)
pub async fn restore(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let ip = request.ip().to_string();
    match commands::restore(actor(&user, &session, &ip), id).await? {
        Ok(()) => present(user.id, id, 200).await,
        Err(fail) => Ok(failure(fail)),
    }
}
