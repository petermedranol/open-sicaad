//! `POST /api/auth/accept-invitation` (público): la lógica está en `users::invitation::accept`.

use laravel::prelude::*;

use crate::users::invitation::{self, Acceptance};

#[laravel::input]
struct AcceptInput {
    token: Option<String>,
    email: Option<String>,
    password: Option<String>,
    password_confirmation: Option<String>,
}

pub async fn accept_invitation(request: Request) -> laravel::Result<Response> {
    let input: AcceptInput = request.parse()?;
    let ip = request.ip().to_string();
    invitation::accept(
        Acceptance {
            token: input.token.unwrap_or_default(),
            email: input.email.unwrap_or_default(),
            password: input.password.unwrap_or_default(),
            confirmation: input.password_confirmation,
        },
        &ip,
    )
    .await
}
