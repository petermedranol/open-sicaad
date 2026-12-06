use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE institutions (
            id bigserial PRIMARY KEY,
            name varchar(255) NOT NULL,
            short_name varchar(60) NOT NULL,
            slug varchar(100) NOT NULL UNIQUE,
            logo_path varchar(255),
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE campuses (
            id bigserial PRIMARY KEY,
            institution_id bigint NOT NULL REFERENCES institutions (id) ON DELETE CASCADE,
            code varchar(30) NOT NULL,
            name varchar(255) NOT NULL,
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (institution_id, code),
            UNIQUE (id, institution_id)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
