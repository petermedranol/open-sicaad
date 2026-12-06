//! Modelo de acceso por niveles por menú (docs/users/01, reglas 12, 16, 21), `audit_logs` y retirada de `user_roles`.
//!
//! Orden (regla 21): catálogo de niveles y menús -> backfill transaccional -> verificación -> archivo de
//! `user_roles` -> institución obligatoria -> `DROP TABLE user_roles RESTRICT`. Todo en una transacción.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // 0. El esquema anterior solo conocía cuatro niveles. Una clave desconocida (nivel extra, p. ej. de otra rama)
    //    cambiaría de significado al reescribir prioridades: se aborta y se pide reasignarla antes de migrar.
    let unknown = tx
        .query(
            "SELECT coalesce(string_agg(key, ', '), '') FROM access_levels
             WHERE key NOT IN ('reader', 'operator', 'administrator', 'super_admin', 'platform_admin')",
        )
        .scalar::<String>()
        .await?
        .unwrap_or_default();
    if !unknown.is_empty() {
        return Err(laravel::abort_with(
            500,
            format!(
                "migración abortada: access_levels contiene niveles desconocidos ({unknown}). Reasigna o elimina sus \
                 concesiones y el nivel antes de migrar; no se pueden reubicar de forma segura"
            ),
        ));
    }

    // 1. Catálogo de niveles (regla 12): prioridades con huecos. Se desplazan primero para no chocar con el UNIQUE.
    tx.query("UPDATE access_levels SET priority = priority + 1000").statement().await?;
    tx.query(
        "INSERT INTO access_levels (key, name, priority) VALUES
            ('reader', 'Lectura', 10),
            ('operator', 'Capturista', 20),
            ('administrator', 'Administrador', 30),
            ('super_admin', 'Super administrador', 40),
            ('platform_admin', 'Administrador de plataforma', 50)
         ON CONFLICT (key) DO UPDATE SET name = EXCLUDED.name, priority = EXCLUDED.priority",
    )
    .statement()
    .await?;

    // 2. Catálogo de menús (D19): `is_self` y los menús de este módulo. No se toca `is_active`.
    tx.query("ALTER TABLE menus ADD COLUMN is_self boolean NOT NULL DEFAULT false")
        .statement()
        .await?;
    for sql in [
        "INSERT INTO menus (parent_id, key, label, icon, route, sort_order, is_self) VALUES
            (NULL, 'dashboard', 'Inicio', 'home', '/dashboard', 1, true),
            (NULL, 'settings', 'Configuración', 'settings', '/settings', 2, false),
            (NULL, 'platform', 'Plataforma', 'building', '/platform', 3, false)
         ON CONFLICT (key) DO UPDATE SET label = EXCLUDED.label, icon = EXCLUDED.icon, route = EXCLUDED.route,
            parent_id = EXCLUDED.parent_id, sort_order = EXCLUDED.sort_order, is_self = EXCLUDED.is_self",
        "INSERT INTO menus (parent_id, key, label, icon, route, sort_order, is_self)
         SELECT p.id, c.key, c.label, c.icon, c.route, c.sort_order, c.is_self FROM (VALUES
            ('settings', 'settings.security', 'Seguridad', 'shield', '/settings/security', 1, true),
            ('settings', 'settings.security-admin', 'Seguridad de la plataforma', 'shield-alert', '/settings/security-admin', 2, false),
            ('settings', 'settings.users', 'Usuarios', 'users', '/settings/users', 3, false),
            ('settings', 'settings.accesses', 'Accesos y perfiles', 'key', '/settings/accesses', 4, false),
            ('platform', 'platform.institutions', 'Instituciones', 'building-2', '/platform/institutions', 1, false)
         ) AS c(parent, key, label, icon, route, sort_order, is_self) JOIN menus p ON p.key = c.parent
         ON CONFLICT (key) DO UPDATE SET label = EXCLUDED.label, icon = EXCLUDED.icon, route = EXCLUDED.route,
            parent_id = EXCLUDED.parent_id, sort_order = EXCLUDED.sort_order, is_self = EXCLUDED.is_self",
    ] {
        tx.query(sql).statement().await?;
    }

    // 3. Backfill (regla 21): cada super_admin global (sin institución) pasa a platform_admin en TODOS los
    //    menús (también los inactivos: la obligación de 2FA cuenta las concesiones persistidas); un
    //    super_admin con institución conserva super_admin en todos los menús. Gana el nivel de mayor prioridad.
    tx.query(
        "INSERT INTO menu_user_access (user_id, menu_id, access_level_id)
         SELECT u.id, m.id, target.id
         FROM user_roles ur
         JOIN access_levels cur ON cur.id = ur.access_level_id AND cur.key = 'super_admin'
         JOIN users u ON u.id = ur.user_id
         CROSS JOIN menus m
         JOIN access_levels target ON target.key = CASE WHEN u.institution_id IS NULL AND u.campus_id IS NULL THEN 'platform_admin' ELSE 'super_admin' END
         ON CONFLICT (user_id, menu_id) DO UPDATE SET access_level_id = EXCLUDED.access_level_id, updated_at = now()
         WHERE (SELECT priority FROM access_levels WHERE id = menu_user_access.access_level_id)
             < (SELECT priority FROM access_levels WHERE id = EXCLUDED.access_level_id)",
    )
    .statement()
    .await?;

    // 4. Verificación: abortar si algún super_admin global quedó sin platform_admin en algún menú.
    let missing = tx
        .query(
            "SELECT count(*) FROM user_roles ur
             JOIN access_levels cur ON cur.id = ur.access_level_id AND cur.key = 'super_admin'
             JOIN users u ON u.id = ur.user_id AND u.institution_id IS NULL AND u.campus_id IS NULL
             CROSS JOIN menus m
             WHERE NOT EXISTS (
                SELECT 1 FROM menu_user_access mua JOIN access_levels a ON a.id = mua.access_level_id
                WHERE mua.user_id = u.id AND mua.menu_id = m.id AND a.key = 'platform_admin')",
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    if missing > 0 {
        return Err(laravel::abort_with(
            500,
            "migración abortada: un super_admin global quedó sin platform_admin en algún menú",
        ));
    }

    // 5. Copia de seguridad de lo que se retira.
    tx.query(
        "CREATE TABLE user_roles_archive AS
         SELECT ur.user_id, al.key AS access_level_key, u.institution_id AS institution_id, now() AS archived_at
         FROM user_roles ur JOIN access_levels al ON al.id = ur.access_level_id JOIN users u ON u.id = ur.user_id",
    )
    .statement()
    .await?;

    // 6. Institución obligatoria (regla 16): quien tenga plantel toma la institución de ese plantel; un plantel
    //    inexistente (el esquema anterior no lo impedía con institución nula) se quita; el resto, a la institución
    //    de arranque.
    tx.query(
        "UPDATE users u SET institution_id = c.institution_id FROM campuses c
         WHERE u.institution_id IS NULL AND u.campus_id = c.id",
    )
    .statement()
    .await?;
    tx.query("UPDATE users SET campus_id = NULL WHERE institution_id IS NULL AND campus_id IS NOT NULL")
        .statement()
        .await?;
    tx.query(
        "INSERT INTO institutions (name, short_name, slug)
         SELECT 'Institución principal', 'Principal', 'principal'
         WHERE EXISTS (SELECT 1 FROM users WHERE institution_id IS NULL) AND NOT EXISTS (SELECT 1 FROM institutions)",
    )
    .statement()
    .await?;
    tx.query("UPDATE users SET institution_id = (SELECT min(id) FROM institutions) WHERE institution_id IS NULL")
        .statement()
        .await?;
    // La FK compuesta (campus_id, institution_id) -> campuses(id, institution_id) ya exige que el plantel
    // pertenezca a la institución; con institution_id NOT NULL ahora se evalúa siempre.
    tx.query("ALTER TABLE users ALTER COLUMN institution_id SET NOT NULL")
        .statement()
        .await?;

    // 7. Nadie lee `user_roles` desde el código (login, sesiones, seed, create-admin ya migrados).
    tx.query("DROP TABLE user_roles RESTRICT").statement().await?;

    // 8. Auditoría genérica (regla 22): institución/plantel vigentes al momento del evento y, en traslados,
    //    el origen en columnas aparte (solo lo ve quien tenga alcance sobre ambos).
    tx.query(
        "CREATE TABLE audit_logs (
            id bigserial PRIMARY KEY,
            institution_id bigint REFERENCES institutions (id),
            campus_id bigint REFERENCES campuses (id),
            origin_institution_id bigint REFERENCES institutions (id),
            origin_campus_id bigint REFERENCES campuses (id),
            actor_user_id bigint REFERENCES users (id) ON DELETE SET NULL,
            entity_type text NOT NULL,
            entity_id bigint NOT NULL,
            action text NOT NULL,
            changes jsonb NOT NULL DEFAULT '{}'::jsonb,
            meta jsonb NOT NULL DEFAULT '{}'::jsonb,
            ip inet,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX audit_logs_entity ON audit_logs (entity_type, entity_id, created_at DESC)")
        .statement()
        .await?;
    tx.query("CREATE INDEX audit_logs_institution ON audit_logs (institution_id, created_at DESC)")
        .statement()
        .await?;

    Ok(())
}
