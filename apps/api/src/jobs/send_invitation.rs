use laravel::db;
use laravel::mail;
use laravel::queue::{Queueable, job};
use serde::{Deserialize, Serialize};

use crate::auth::crypto::percent_encode;
use crate::config;
use crate::mail::InvitationMail;
use crate::users::invitation;

/// Crea el token de invitación del usuario y envía el correo (spec 03 reglas 4, 5 y 7). Igual que el reset, el
/// token nunca viaja en el payload de la cola: se genera aquí y en la base solo queda su hash. Se toma el
/// correo VIGENTE con la fila bloqueada: si el correo cambió o la invitación ya no aplica, no se envía nada.
#[derive(Queueable, Serialize, Deserialize)]
pub struct SendInvitation {
    pub user_id: i64,
}

#[job(tries = 3, backoff = 30.seconds())]
impl SendInvitation {
    async fn handle(self) -> laravel::Result<()> {
        // El transporte `log` escribiría el enlace (con el token) en el log: nunca fuera de pruebas.
        if laravel::config().mail.default == "log"
            && laravel::config().app.env != laravel::config::app::Environment::Testing
        {
            return Err(laravel::abort_with(
                500,
                "la invitación no puede usar el transporte `log`",
            ));
        }
        let user_id = self.user_id;
        let token = laravel::str::random(64);
        let issued = db::transaction(async |_| -> laravel::Result<Option<(String, String)>> {
            let row = db::query!(
                "SELECT email, name FROM users WHERE id = {user_id} AND is_active AND deleted_at IS NULL \
                 AND invited_at IS NOT NULL AND invitation_accepted_at IS NULL FOR UPDATE"
            )
            .select_one()
            .await?;
            let Some(row) = row else { return Ok(None) };
            let (email, name): (String, String) = (row.try_get("email")?, row.try_get("name")?);
            invitation::store_token(&email, &token).await?;
            Ok(Some((email, name)))
        })
        .await?;
        let Some((email, name)) = issued else { return Ok(()) };
        let cfg = config::auth_security();
        let url = format!(
            "{}/accept-invitation?token={}&email={}",
            cfg.frontend_url.trim_end_matches('/'),
            token,
            percent_encode(&email.to_lowercase())
        );
        mail::to((email.as_str(), name.as_str()))
            .send(InvitationMail {
                url,
                hours: cfg.invitation_ttl_hours,
            })
            .await?;
        Ok(())
    }
}
