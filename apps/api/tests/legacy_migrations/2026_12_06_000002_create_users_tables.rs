use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Sin remember_token (D15). El plantel debe pertenecer a la institución del usuario (FK compuesta;
    // con institution_id NULL no se evalúa, como en super_admin).
    tx.query(
        "CREATE TABLE users (
            id bigserial PRIMARY KEY,
            institution_id bigint REFERENCES institutions (id),
            campus_id bigint,
            name varchar(255) NOT NULL,
            email varchar(255) NOT NULL,
            password varchar(255) NOT NULL,
            is_active boolean NOT NULL DEFAULT true,
            auth_version integer NOT NULL DEFAULT 1,
            two_factor_secret text,
            two_factor_confirmed_at timestamptz,
            two_factor_last_step bigint,
            last_login_at timestamptz,
            last_login_ip varchar(45),
            password_changed_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            deleted_at timestamptz,
            FOREIGN KEY (campus_id, institution_id) REFERENCES campuses (id, institution_id)
        )",
    )
    .statement()
    .await?;
    tx.query("CREATE UNIQUE INDEX users_email_lower_unique ON users (lower(email))")
        .statement()
        .await?;

    tx.query(
        "CREATE TABLE two_factor_recovery_codes (
            id bigserial PRIMARY KEY,
            user_id bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            code_hash varchar(128) NOT NULL,
            used_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX two_factor_recovery_codes_lookup ON two_factor_recovery_codes (user_id, code_hash)")
        .statement()
        .await?;

    // Guarda el hash SHA-256 del token, nunca el token.
    tx.query(
        "CREATE TABLE password_reset_tokens (
            email varchar(255) PRIMARY KEY,
            token_hash varchar(128) NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    Ok(())
}
