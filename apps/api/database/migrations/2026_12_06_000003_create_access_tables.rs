use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE access_levels (
            id bigserial PRIMARY KEY,
            key varchar(30) NOT NULL UNIQUE,
            name varchar(100) NOT NULL,
            priority integer NOT NULL UNIQUE
        )",
        "CREATE TABLE user_roles (
            user_id bigint PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
            access_level_id bigint NOT NULL REFERENCES access_levels (id)
        )",
        "CREATE TABLE menus (
            id bigserial PRIMARY KEY,
            parent_id bigint REFERENCES menus (id) ON DELETE CASCADE,
            key varchar(100) NOT NULL UNIQUE,
            label varchar(100) NOT NULL,
            icon varchar(60),
            route varchar(255),
            sort_order integer NOT NULL DEFAULT 0,
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE TABLE menu_user_access (
            user_id bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            menu_id bigint NOT NULL REFERENCES menus (id) ON DELETE CASCADE,
            access_level_id bigint NOT NULL REFERENCES access_levels (id),
            granted_by bigint REFERENCES users (id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (user_id, menu_id)
        )",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
