use laravel::http::client;
use laravel::mail::{Email, SentMessage, Transport};
use serde_json::json;

/// Laravel Rust no trae SMTP: el laboratorio entrega a Mailpit por su API HTTP (`/api/v1/send`).
pub struct MailpitTransport {
    pub url: String,
}

impl Transport for MailpitTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let address = |a: &laravel::mail::Address| json!({ "Email": a.email(), "Name": a.name().unwrap_or("") });
        let to: Vec<_> = email.to().iter().map(address).collect();
        let body = json!({
            "From": address(email.from()),
            "To": to,
            "Subject": email.subject(),
            "HTML": email.html(),
            "Text": email.text(),
        });
        client::post(format!("{}/api/v1/send", self.url.trim_end_matches('/')))
            .json(body)
            .ensure_successful()
            .await?;
        Ok(SentMessage::new("mailpit"))
    }
}
