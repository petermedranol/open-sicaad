use laravel::db::AnyTransaction;

// El schema "core" lo crea infra/postgres/init (aquí solo se asegura, p. ej. en las BD de prueba); lo usa el servicio Rust `core` y la prueba de humo.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE SCHEMA IF NOT EXISTS core").statement().await?;
    tx.query(
        "CREATE TABLE IF NOT EXISTS core.demo_events (
            id bigserial PRIMARY KEY,
            name varchar(255) NOT NULL,
            payload jsonb,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    Ok(())
}
