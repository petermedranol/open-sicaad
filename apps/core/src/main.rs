use std::sync::Arc;

use open_sicaad_core::{AppState, Config, SERVICE_NAME, connect_pg_lazy, router, subscribe_loop};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cfg = Config::from_env().expect("invalid configuration");
    let pg = connect_pg_lazy(cfg.pg_options());
    let redis = redis::Client::open(cfg.redis_info().expect("invalid redis settings"))
        .expect("invalid redis settings");

    tokio::spawn(subscribe_loop(redis.clone(), cfg.redis_channel.clone()));

    let app = router(Arc::new(AppState { pg, redis }));
    let listener = tokio::net::TcpListener::bind(&cfg.bind_addr)
        .await
        .expect("cannot bind address");
    tracing::info!(service = SERVICE_NAME, addr = %cfg.bind_addr, "listening");
    axum::serve(listener, app).await.expect("server error");
}
