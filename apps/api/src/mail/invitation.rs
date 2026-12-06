use laravel::mail::Mailable;
use serde::Serialize;

#[derive(Mailable, Serialize)]
#[mail(
    subject = "Te invitaron a Open SICAAD",
    view = "mail.invitation",
    text = "mail.invitation-text"
)]
pub struct InvitationMail {
    pub url: String,
    pub hours: i64,
}
