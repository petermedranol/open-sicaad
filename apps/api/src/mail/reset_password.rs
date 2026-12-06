use laravel::mail::Mailable;
use serde::Serialize;

#[derive(Mailable, Serialize)]
#[mail(
    subject = "Restablece tu contraseña de Open SICAAD",
    view = "mail.reset-password",
    text = "mail.reset-password-text"
)]
pub struct ResetPasswordMail {
    pub url: String,
    pub minutes: i64,
}
