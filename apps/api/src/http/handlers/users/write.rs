//! Crear y editar.

use laravel::auth::Auth;
use laravel::prelude::*;

use super::{actor, failure, present};
use crate::auth::AuthUser;
use crate::users::{commands, input};

fn body(request: &Request) -> Result<input::Raw, Response> {
    input::parse(request.content().map(|bytes| bytes.as_ref())).map_err(failure_invalid)
}

fn failure_invalid(errors: crate::users::Errors) -> Response {
    failure(crate::users::Failure::Invalid(errors))
}

/// `POST /api/users` -> 201 `{ user }`
pub async fn store(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let raw = match body(&request) {
        Ok(raw) => raw,
        Err(response) => return Ok(response),
    };
    let ip = request.ip().to_string();
    match commands::create(actor(&user, &session, &ip), &raw).await? {
        Ok(id) => present(user.id, id, 201).await,
        Err(fail) => Ok(failure(fail)),
    }
}

/// `PUT /api/users/{id}` -> `{ user }`
pub async fn update(
    auth: Auth<AuthUser>,
    session: Session,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let user = auth.user().await?.or_abort(401)?;
    let raw = match body(&request) {
        Ok(raw) => raw,
        Err(response) => return Ok(response),
    };
    let ip = request.ip().to_string();
    match commands::update(actor(&user, &session, &ip), id, &raw).await? {
        Ok(()) => present(user.id, id, 200).await,
        Err(fail) => Ok(failure(fail)),
    }
}
