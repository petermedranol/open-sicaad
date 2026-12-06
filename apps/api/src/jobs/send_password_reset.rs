use laravel::db;
use laravel::mail;
use laravel::queue::{Queueable, job};
use serde::{Deserialize, Serialize};

use crate::auth::crypto::{percent_encode, sha256_hex};
use crate::auth::throttle::{now_secs, ts};
use crate::auth::users;
use crate::config;
use crate::mail::ResetPasswordMail;

/// Crea el token de restablecimiento y envía el correo. El token nunca viaja en el payload de la cola:
/// se genera aquí, dentro del worker, y en la base solo queda su hash.
#[derive(Queueable, Serialize, Deserialize)]
pub struct SendPasswordReset {
    pub email: String,
}

#[job(tries = 3, backoff = 30.seconds())]
impl SendPasswordReset {
    async fn handle(self) -> laravel::Result<()> {
        // El transporte `log` escribiría el enlace (con el token) en el log: nunca fuera de pruebas.
        if laravel::config().mail.default == "log"
            && laravel::config().app.env != laravel::config::app::Environment::Testing
        {
            return Err(laravel::abort_with(
                500,
                "el correo de restablecimiento no puede usar el transporte `log`",
            ));
        }
        let Some(user) = users::find_by_email(&self.email).await? else {
            return Ok(());
        };
        if !user.is_active {
            return Ok(());
        }
        // Una invitación pendiente se acepta con SU enlace: un reset no puede saltarla ni invalidarla.
        if crate::users::invitation::is_pending(user.id).await? {
            return Ok(());
        }

        let token = laravel::str::random(64);
        let (email, hash, now) = (user.email.to_lowercase(), sha256_hex(&token), ts(now_secs()));
        db::query!(
            "INSERT INTO password_reset_tokens (email, token_hash, created_at, purpose) VALUES ({email}, {hash}, {now}, 'reset') \
             ON CONFLICT (email) DO UPDATE SET token_hash = EXCLUDED.token_hash, created_at = EXCLUDED.created_at, \
                purpose = 'reset'"
        )
        .update()
        .await?;

        let cfg = config::auth_security();
        let url = format!(
            "{}/reset-password?token={}&email={}",
            cfg.frontend_url.trim_end_matches('/'),
            token,
            percent_encode(&email)
        );
        mail::to((user.email.as_str(), user.name.as_str()))
            .send(ResetPasswordMail {
                url,
                minutes: cfg.reset_ttl_minutes,
            })
            .await?;
        Ok(())
    }
}
