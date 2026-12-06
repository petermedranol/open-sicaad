use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::redis;
use serde::{Deserialize, Serialize};
use serde_json::json;

const CHANNEL: &str = "open-sicaad.events";

/// Escribe una fila en `core.demo_events` y avisa al servicio Rust `core` por pub/sub (prueba de humo).
#[derive(Queueable, Serialize, Deserialize)]
pub struct DemoPing {
    pub reference: String,
}

#[job]
impl DemoPing {
    async fn handle(self) -> laravel::Result<()> {
        let payload = json!({ "ref": self.reference, "source": "laravel" });
        let body = payload.to_string();
        let id =
            db::query!("INSERT INTO core.demo_events (name, payload) VALUES ('DemoPing', {body}::jsonb) RETURNING id")
                .insert_returning_id()
                .await?
                .unwrap_or_default();

        let message = json!({ "event": "DemoPing", "id": id, "ref": self.reference, "source": "laravel" }).to_string();
        let connection = redis::default_connection()?;
        let _: usize = connection.publish(CHANNEL, message).await?;
        Ok(())
    }
}
