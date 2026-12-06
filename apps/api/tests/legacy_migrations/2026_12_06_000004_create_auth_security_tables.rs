use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE auth_events (
            id bigserial PRIMARY KEY,
            user_id bigint REFERENCES users (id) ON DELETE SET NULL,
            email_normalized varchar(255),
            event varchar(64) NOT NULL,
            ip inet,
            user_agent text,
            meta jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE INDEX auth_events_user_created ON auth_events (user_id, created_at)",
        "CREATE INDEX auth_events_event_created ON auth_events (event, created_at)",
        "CREATE TABLE login_throttles (
            id bigserial PRIMARY KEY,
            scope varchar(20) NOT NULL CHECK (scope IN ('ip', 'account_ip', 'account')),
            key varchar(255) NOT NULL,
            failures integer NOT NULL DEFAULT 0,
            window_started_at timestamptz NOT NULL,
            locked_until timestamptz,
            last_failure_at timestamptz,
            UNIQUE (scope, key)
        )",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
