//! Correcciones de la fase 1 (revisión de Codex):
//! - las concesiones de `administrator` o más en `settings.security` (que autorizaban las rutas admin) pasan al
//!   menú nuevo `settings.security-admin` con el mismo nivel (el más alto gana);
//! - `auth_events` guarda la institución y el plantel del usuario AL MOMENTO del evento (alcance histórico), igual
//!   que `audit_logs`; un trigger los rellena en toda inserción (también los del trigger de desactivación).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "INSERT INTO menu_user_access (user_id, menu_id, access_level_id)
         SELECT old.user_id, target.id, old.access_level_id
         FROM menu_user_access old
         JOIN menus source ON source.id = old.menu_id AND source.key = 'settings.security'
         JOIN access_levels level ON level.id = old.access_level_id
         JOIN menus target ON target.key = 'settings.security-admin'
         WHERE level.priority >= (SELECT priority FROM access_levels WHERE key = 'administrator')
         ON CONFLICT (user_id, menu_id) DO UPDATE SET access_level_id = EXCLUDED.access_level_id, updated_at = now()
         WHERE (SELECT priority FROM access_levels WHERE id = menu_user_access.access_level_id)
             < (SELECT priority FROM access_levels WHERE id = EXCLUDED.access_level_id)",
    )
    .statement()
    .await?;

    tx.query("ALTER TABLE auth_events ADD COLUMN institution_id bigint, ADD COLUMN campus_id bigint")
        .statement()
        .await?;
    // Lo anterior se rellena con el lugar actual del usuario (lo único que se conoce).
    tx.query(
        "UPDATE auth_events e SET institution_id = u.institution_id, campus_id = u.campus_id
         FROM users u WHERE u.id = e.user_id",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE FUNCTION auth_events_fill_scope() RETURNS trigger AS $$
         BEGIN
             IF NEW.user_id IS NOT NULL AND NEW.institution_id IS NULL THEN
                 SELECT institution_id, campus_id INTO NEW.institution_id, NEW.campus_id FROM users WHERE id = NEW.user_id;
             END IF;
             RETURN NEW;
         END
         $$ LANGUAGE plpgsql",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TRIGGER auth_events_fill_scope BEFORE INSERT ON auth_events
         FOR EACH ROW EXECUTE FUNCTION auth_events_fill_scope()",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX auth_events_scope ON auth_events (institution_id, campus_id, id DESC)")
        .statement()
        .await?;
    Ok(())
}
