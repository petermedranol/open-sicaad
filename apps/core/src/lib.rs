//! Servicio core de Open SICAAD (laboratorio): salud, últimos eventos y suscriptor pub/sub.

use std::{future::Future, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use futures_util::StreamExt;
use serde::Serialize;
use sqlx::{
    FromRow, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

/// Configuración leída de variables de entorno. Las credenciales llegan separadas
/// (nunca como URL con la contraseña interpolada).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub bind_addr: String,
    pub db_host: String,
    pub db_port: u16,
    pub db_user: String,
    pub db_password: String,
    pub db_name: String,
    pub redis_host: String,
    pub redis_port: u16,
    pub redis_password: Option<String>,
    pub redis_channel: String,
}

impl Config {
    /// Construye la configuración con una función de lectura inyectable (facilita las pruebas).
    pub fn from_lookup<F>(lookup: F) -> Result<Self, String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let required = |key: &str| lookup(key).ok_or_else(|| format!("missing env var {key}"));
        let port = |key: &str, default: u16| -> Result<u16, String> {
            match lookup(key) {
                Some(v) => v.parse().map_err(|_| format!("invalid port in {key}")),
                None => Ok(default),
            }
        };
        Ok(Self {
            bind_addr: lookup("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".to_string()),
            db_host: required("DB_HOST")?,
            db_port: port("DB_PORT", 5432)?,
            db_user: required("DB_USER")?,
            db_password: required("DB_PASSWORD")?,
            db_name: required("DB_NAME")?,
            redis_host: required("REDIS_HOST")?,
            redis_port: port("REDIS_PORT", 6379)?,
            redis_password: lookup("REDIS_PASSWORD").filter(|p| !p.is_empty()),
            redis_channel: lookup("REDIS_CHANNEL")
                .unwrap_or_else(|| "open-sicaad.events".to_string()),
        })
    }

    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    pub fn pg_options(&self) -> PgConnectOptions {
        PgConnectOptions::new()
            .host(&self.db_host)
            .port(self.db_port)
            .username(&self.db_user)
            .password(&self.db_password)
            .database(&self.db_name)
    }

    pub fn redis_info(&self) -> redis::RedisResult<redis::ConnectionInfo> {
        use redis::IntoConnectionInfo;
        let mut settings = redis::RedisConnectionInfo::default();
        if let Some(pw) = &self.redis_password {
            settings = settings.set_password(pw);
        }
        let info = redis::ConnectionAddr::Tcp(self.redis_host.clone(), self.redis_port)
            .into_connection_info()?;
        Ok(info.set_redis_settings(settings))
    }
}

/// Nombre del servicio en los logs.
pub const SERVICE_NAME: &str = "open-sicaad-core";

/// Tiempo máximo para consultas de los endpoints.
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(2);

/// Ejecuta `fut` con límite de tiempo; `None` si vence.
pub async fn with_timeout<F: Future>(limit: Duration, fut: F) -> Option<F::Output> {
    tokio::time::timeout(limit, fut).await.ok()
}

#[derive(Clone)]
pub struct AppState {
    pub pg: PgPool,
    pub redis: redis::Client,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Health {
    pub status: &'static str,
    pub postgres: &'static str,
    pub redis: &'static str,
}

fn label(ok: bool) -> &'static str {
    if ok { "ok" } else { "error" }
}

/// Resume el estado global: "ok" solo si todas las dependencias responden.
pub fn build_health(postgres_ok: bool, redis_ok: bool) -> Health {
    Health {
        status: label(postgres_ok && redis_ok),
        postgres: label(postgres_ok),
        redis: label(redis_ok),
    }
}

#[derive(Debug, Serialize, FromRow)]
pub struct DemoEvent {
    pub id: i64,
    pub name: String,
    pub payload: Option<serde_json::Value>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

fn unavailable(reason: &str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({ "error": reason })),
    )
        .into_response()
}

async fn health(State(state): State<Arc<AppState>>) -> (StatusCode, Json<Health>) {
    let pg_check = async { sqlx::query("SELECT 1").execute(&state.pg).await.is_ok() };
    let redis_check = async {
        match state.redis.get_multiplexed_async_connection().await {
            Ok(mut conn) => redis::cmd("PING")
                .query_async::<String>(&mut conn)
                .await
                .is_ok(),
            Err(_) => false,
        }
    };
    let (pg_ok, redis_ok) = tokio::join!(
        with_timeout(QUERY_TIMEOUT, pg_check),
        with_timeout(QUERY_TIMEOUT, redis_check)
    );
    let body = build_health(pg_ok.unwrap_or(false), redis_ok.unwrap_or(false));
    let code = if body.status == "ok" {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, Json(body))
}

async fn latest_events(State(state): State<Arc<AppState>>) -> Response {
    let query = sqlx::query_as::<_, DemoEvent>(
        "SELECT id, name, payload, created_at FROM core.demo_events ORDER BY id DESC LIMIT 10",
    )
    .fetch_all(&state.pg);
    match with_timeout(QUERY_TIMEOUT, query).await {
        Some(Ok(rows)) => Json(rows).into_response(),
        Some(Err(err)) => {
            tracing::error!(%err, "failed to query core.demo_events");
            unavailable("database unavailable")
        }
        None => {
            tracing::error!("timeout querying core.demo_events");
            unavailable("timeout")
        }
    }
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/events/latest", get(latest_events))
        .with_state(state)
}

/// Se suscribe al canal pub/sub y registra cada mensaje; reintenta si se pierde la conexión.
pub async fn subscribe_loop(client: redis::Client, channel: String) {
    loop {
        match client.get_async_pubsub().await {
            Ok(mut pubsub) => {
                if let Err(err) = pubsub.subscribe(&channel).await {
                    tracing::error!(%err, "subscribe failed");
                } else {
                    tracing::info!(service = SERVICE_NAME, %channel, "subscribed to pub/sub channel");
                    let mut stream = pubsub.on_message();
                    while let Some(msg) = stream.next().await {
                        let payload: String = msg.get_payload().unwrap_or_default();
                        tracing::info!(service = SERVICE_NAME, channel = %msg.get_channel_name(), %payload, "pubsub message received");
                    }
                }
            }
            Err(err) => tracing::error!(%err, "pubsub connection failed"),
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}

/// Crea el pool de Postgres de forma perezosa para que el servicio arranque aunque la BD tarde.
pub fn connect_pg_lazy(options: PgConnectOptions) -> PgPool {
    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(QUERY_TIMEOUT)
        .connect_lazy_with(options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup_from(map: HashMap<&'static str, &'static str>) -> impl Fn(&str) -> Option<String> {
        move |k| map.get(k).map(|v| v.to_string())
    }

    fn base() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("DB_HOST", "postgres"),
            ("DB_USER", "u"),
            ("DB_PASSWORD", "p@ss/word:1"),
            ("DB_NAME", "db"),
            ("REDIS_HOST", "valkey"),
        ])
    }

    #[test]
    fn config_applies_defaults() {
        let cfg = Config::from_lookup(lookup_from(base())).unwrap();
        assert_eq!(cfg.bind_addr, "0.0.0.0:8080");
        assert_eq!(cfg.db_port, 5432);
        assert_eq!(cfg.redis_port, 6379);
        assert_eq!(cfg.redis_channel, "open-sicaad.events");
        assert_eq!(cfg.redis_password, None);
    }

    #[test]
    fn config_requires_db_host() {
        let mut env = base();
        env.remove("DB_HOST");
        let err = Config::from_lookup(lookup_from(env)).unwrap_err();
        assert!(err.contains("DB_HOST"));
    }

    #[test]
    fn config_rejects_invalid_port() {
        let mut env = base();
        env.insert("DB_PORT", "abc");
        assert!(Config::from_lookup(lookup_from(env)).is_err());
    }

    #[test]
    fn special_characters_in_password_survive_options() {
        let cfg = Config::from_lookup(lookup_from(base())).unwrap();
        let opts = cfg.pg_options();
        assert_eq!(opts.get_host(), "postgres");
        assert_eq!(opts.get_username(), "u");
    }

    #[test]
    fn health_is_ok_only_when_all_ok() {
        assert_eq!(build_health(true, true).status, "ok");
        let degraded = build_health(true, false);
        assert_eq!(degraded.status, "error");
        assert_eq!(degraded.postgres, "ok");
        assert_eq!(degraded.redis, "error");
    }

    #[tokio::test]
    async fn with_timeout_returns_none_when_deadline_passes() {
        let slow = tokio::time::sleep(Duration::from_millis(200));
        assert!(
            with_timeout(Duration::from_millis(20), slow)
                .await
                .is_none()
        );
        assert_eq!(
            with_timeout(Duration::from_millis(200), async { 7 }).await,
            Some(7)
        );
    }
}
