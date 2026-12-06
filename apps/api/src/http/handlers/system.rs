//! Salud del sistema y la tarea de demostración de la prueba de humo.

use laravel::db;
use laravel::http::client;
use laravel::prelude::*;
use laravel::redis;
use serde_json::{Value, json};

use crate::jobs::DemoPing;

fn status(ok: bool) -> &'static str {
    if ok { "ok" } else { "error" }
}

/// Estado de la app y de sus dependencias: Postgres, Valkey y el servicio Rust `core`.
pub async fn health() -> Response {
    let postgres = db::query!("SELECT 1").select_one().await.is_ok();
    let valkey = redis::exists("health:probe").await.is_ok();
    let core_url = std::env::var("CORE_URL").unwrap_or_else(|_| "http://core:8080".to_owned());
    let core = matches!(client::get(format!("{core_url}/health")).await, Ok(response) if response.successful());

    let body: Value =
        json!({ "app": "ok", "postgres": status(postgres), "redis": status(valkey), "core": status(core) });
    let code = if postgres && valkey && core { 200 } else { 503 };
    Json(body).into_response().with_status(code)
}

/// Encola un DemoPing; el worker lo procesa y lo publica en Valkey (solo laboratorio).
pub async fn demo_job() -> laravel::Result<Response> {
    let reference = laravel::str::uuid().to_string();
    DemoPing {
        reference: reference.clone(),
    }
    .dispatch()
    .await?;
    Ok(Json(json!({ "queued": true, "ref": reference }))
        .into_response()
        .with_status(202))
}
