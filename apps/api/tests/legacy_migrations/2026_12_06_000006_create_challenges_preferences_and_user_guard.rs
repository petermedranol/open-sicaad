use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Desafíos de 2FA consumibles de forma atómica (DELETE ... RETURNING), independientes de la sesión.
    tx.query(
        "CREATE TABLE two_factor_challenges (
            id varchar(64) PRIMARY KEY,
            user_id bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            auth_version integer NOT NULL,
            expires_at timestamptz NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX two_factor_challenges_user ON two_factor_challenges (user_id)").statement().await?;

    tx.query(
        "CREATE TABLE user_preferences (
            user_id bigint PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
            preferences jsonb NOT NULL DEFAULT '{}'::jsonb,
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    // Toda desactivación o reactivación (también un UPDATE directo) incrementa auth_version, borra las
    // sesiones y los desafíos pendientes del usuario y deja auditoría (spec 01 #21).
    tx.query(
        "CREATE FUNCTION users_guard_activation() RETURNS trigger AS $$
        BEGIN
            IF OLD.is_active IS DISTINCT FROM NEW.is_active
               OR (NEW.deleted_at IS NOT NULL AND OLD.deleted_at IS NULL) THEN
                NEW.auth_version := OLD.auth_version + 1;
                DELETE FROM sessions WHERE user_id = NEW.id;
                DELETE FROM two_factor_challenges WHERE user_id = NEW.id;
                IF OLD.is_active AND (NOT NEW.is_active OR NEW.deleted_at IS NOT NULL) THEN
                    INSERT INTO auth_events (user_id, email_normalized, event, meta)
                    VALUES (NEW.id, lower(NEW.email), 'user_deactivated',
                            jsonb_strip_nulls(jsonb_build_object('actor_id',
                                nullif(current_setting('app.actor_id', true), '')::bigint)));
                END IF;
            END IF;
            RETURN NEW;
        END
        $$ LANGUAGE plpgsql",
    )
    .statement()
    .await?;
    tx.query("CREATE TRIGGER users_guard_activation BEFORE UPDATE ON users FOR EACH ROW EXECUTE FUNCTION users_guard_activation()")
        .statement()
        .await?;

    Ok(())
}
