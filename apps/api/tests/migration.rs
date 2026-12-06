//! Reglas 12 y 21: la migración del modelo de acceso se ejecuta sobre una base con el esquema ANTERIOR ya
//! migrado (las seis migraciones de `tests/legacy_migrations`, copias congeladas de las originales) con datos
//! reales del laboratorio, y se comprueba la matriz completa de niveles después.
mod common;

use app::auth::access::AccessContext;
use common::*;
use laravel::Application;
use laravel::testing::prelude::*;

laravel::db::migrations!(fn legacy_migrations = "tests/legacy_migrations");

const ENVS: [(&str, &str); 9] = [
    ("APP_ENV", "testing"),
    ("BCRYPT_ROUNDS", "4"),
    ("CACHE_STORE", "memory"),
    ("MAIL_MAILER", "log"),
    ("QUEUE_CONNECTION", "sync"),
    ("SESSION_DRIVER", "database"),
    ("SESSION_COOKIE", "open-sicaad-session"),
    ("SESSION_SECURE_COOKIE", "false"),
    ("CAPTCHA_DRIVER", "none"),
];

fn mig_url() -> Option<String> {
    let base = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .ok()?;
    let (head, _) = base.rsplit_once('/')?;
    Some(format!("{head}/open_sicaad_mig"))
}

/// La aplicación COMPLETA (todas las migraciones) sobre la base de migración.
fn full_app() -> Application {
    let mut builder = app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs(ENVS);
    if let Some(url) = mig_url() {
        builder = builder.with_env("DATABASE_URL", url);
    }
    builder.create()
}

/// Una aplicación que solo conoce las migraciones anteriores: deja la base como estaba antes de este cambio.
fn legacy_app() -> Application {
    let mut builder = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(ENVS)
        .with_migrations(legacy_migrations());
    if let Some(url) = mig_url() {
        builder = builder.with_env("DATABASE_URL", url);
    }
    builder.create()
}

/// Datos del laboratorio anterior: niveles con sus prioridades, menús, usuarios y `user_roles`.
async fn seed_legacy(priorities: [i32; 4]) -> laravel::Result<()> {
    use laravel::db;
    for ((key, name), priority) in [
        ("reader", "Lectura"),
        ("operator", "Capturista"),
        ("administrator", "Administrador"),
        ("super_admin", "Super administrador"),
    ]
    .into_iter()
    .zip(priorities)
    {
        db::query!("INSERT INTO access_levels (key, name, priority) VALUES ({key}, {name}, {priority})")
            .insert()
            .await?;
    }
    db::query!("INSERT INTO institutions (name, short_name, slug) VALUES ('Institución Demo', 'Demo', 'demo')")
        .insert()
        .await?;
    db::query!("INSERT INTO institutions (name, short_name, slug) VALUES ('Otra', 'Otra', 'otra')")
        .insert()
        .await?;
    db::query!("INSERT INTO campuses (institution_id, code, name) SELECT id, 'A', 'Plantel A' FROM institutions WHERE slug = 'demo'")
        .insert()
        .await?;
    db::query!("INSERT INTO campuses (institution_id, code, name) SELECT id, 'X', 'Plantel X' FROM institutions WHERE slug = 'otra'")
        .insert()
        .await?;
    for (key, parent, label, route, sort) in [
        ("dashboard", None, "Inicio", "/dashboard", 1),
        ("settings", None, "Configuración", "/settings", 2),
        (
            "settings.security",
            Some("settings"),
            "Seguridad",
            "/settings/security",
            1,
        ),
    ] {
        let parent_id: Option<i64> = match parent {
            Some(parent) => {
                db::query!("SELECT id FROM menus WHERE key = {parent}")
                    .scalar::<i64>()
                    .await?
            }
            None => None,
        };
        db::query!("INSERT INTO menus (parent_id, key, label, icon, route, sort_order) VALUES ({parent_id}, {key}, {label}, 'x', {route}, {sort})")
            .insert()
            .await?;
    }
    // (correo, nivel anterior, institución?, plantel?)
    for (email, level, with_institution, with_campus) in [
        ("root@example.org", "super_admin", false, false), // super_admin GLOBAL del laboratorio
        ("root2@example.org", "super_admin", false, false), // otro global, con una concesión previa menor
        ("inst@example.org", "super_admin", true, false),  // super_admin de una institución
        ("admin@example.org", "administrator", true, true),
        ("reader@example.org", "reader", true, true),
        ("loose@example.org", "reader", false, false), // sin institución (antes permitido)
    ] {
        let institution = db::query!("SELECT id FROM institutions WHERE slug = 'demo'")
            .scalar::<i64>()
            .await?
            .filter(|_| with_institution);
        let campus = db::query!("SELECT id FROM campuses WHERE code = 'A'")
            .scalar::<i64>()
            .await?
            .filter(|_| with_campus);
        let id = db::query!(
            "INSERT INTO users (institution_id, campus_id, name, email, password) VALUES ({institution}, {campus}, {email}, {email}, 'x') RETURNING id"
        )
        .insert_returning_id()
        .await?
        .unwrap();
        db::query!(
            "INSERT INTO user_roles (user_id, access_level_id) SELECT {id}, id FROM access_levels WHERE key = {level}"
        )
        .insert()
        .await?;
    }
    // Institución nula con plantel de la SEGUNDA institución (se deriva de él) y con un plantel que no existe
    // (el esquema anterior no lo impedía: se quita y el usuario pasa a la institución de arranque).
    for (email, campus_sql_ok) in [("orphan@example.org", true), ("ghost@example.org", false)] {
        let campus: i64 = if campus_sql_ok {
            db::query!("SELECT id FROM campuses WHERE code = 'X'")
                .scalar::<i64>()
                .await?
                .unwrap()
        } else {
            999_999
        };
        let id = db::query!(
            "INSERT INTO users (institution_id, campus_id, name, email, password) VALUES (NULL, {campus}, {email}, {email}, 'x') RETURNING id"
        )
        .insert_returning_id()
        .await?
        .unwrap();
        db::query!(
            "INSERT INTO user_roles (user_id, access_level_id) SELECT {id}, id FROM access_levels WHERE key = 'reader'"
        )
        .insert()
        .await?;
    }
    db::query!(
        "INSERT INTO menu_user_access (user_id, menu_id, access_level_id) \
         SELECT u.id, m.id, al.id FROM users u, menus m, access_levels al \
         WHERE (u.email, m.key, al.key) IN (('admin@example.org', 'settings.security', 'administrator'), ('reader@example.org', 'dashboard', 'reader'), \
                                            ('root2@example.org', 'dashboard', 'reader'), ('inst@example.org', 'dashboard', 'operator'))"
    )
    .insert()
    .await?;
    Ok(())
}

#[laravel::test(app = full_app)]
async fn the_access_model_migration_keeps_the_labs_access_on_a_legacy_database(
    app: Application,
) -> laravel::Result<()> {
    if mig_url().is_none() {
        eprintln!("sin TEST_DATABASE_URL: se omite la prueba de migración");
        return Ok(());
    }
    // Un nivel desconocido (p. ej. `observador`, prioridad 0): la migración ABORTA entera (nada a medias) en vez de
    // reubicarlo en 1000 con alcance total.
    {
        let legacy = legacy_app();
        legacy.command("migrate:fresh --force").await.assert_successful();
        legacy
            .scope(async || {
                seed_legacy([10, 20, 30, 40]).await.unwrap();
                laravel::db::query!(
                    "INSERT INTO access_levels (key, name, priority) VALUES ('observador', 'Observador', 0)"
                )
                .insert()
                .await
                .unwrap();
            })
            .await;
        app.command("migrate --force").await.assert_failed();
        let state = legacy
            .scope(async || {
                let roles = laravel::db::query!("SELECT to_regclass('user_roles') IS NOT NULL")
                    .scalar::<bool>()
                    .await
                    .unwrap();
                let observer = laravel::db::query!("SELECT priority FROM access_levels WHERE key = 'observador'")
                    .scalar::<i32>()
                    .await
                    .unwrap();
                let audit_logs = laravel::db::query!("SELECT to_regclass('audit_logs') IS NOT NULL")
                    .scalar::<bool>()
                    .await
                    .unwrap();
                (roles, observer, audit_logs)
            })
            .await;
        assert_eq!(
            state,
            (Some(true), Some(0), Some(false)),
            "la migración debe revertirse entera"
        );
    }
    // Las dos variantes de prioridades que existieron: la spec original (1–4) y la que sembró el laboratorio (10–40).
    for priorities in [[1, 2, 3, 4], [10, 20, 30, 40]] {
        let legacy = legacy_app();
        legacy.command("migrate:fresh --force").await.assert_successful();
        legacy.scope(async || seed_legacy(priorities).await.unwrap()).await;
        // Antes: user_roles existe y no hay menús nuevos ni audit_logs.
        let before = legacy
            .scope(async || {
                laravel::db::query!("SELECT to_regclass('user_roles') IS NOT NULL")
                    .scalar::<bool>()
                    .await
                    .unwrap()
                    .unwrap()
            })
            .await;
        assert!(before);

        app.command("migrate --force").await.assert_successful();

        // 12: las cinco prioridades quedan en 10..50.
        for (key, priority) in [
            ("reader", 10),
            ("operator", 20),
            ("administrator", 30),
            ("super_admin", 40),
            ("platform_admin", 50),
        ] {
            let actual = laravel::db::query!("SELECT priority FROM access_levels WHERE key = {key}")
                .scalar::<i32>()
                .await?;
            assert_eq!(actual, Some(priority), "{key} (desde {priorities:?})");
        }
        let all_menus = laravel::db::query!("SELECT count(*) FROM menus")
            .scalar::<i64>()
            .await?
            .unwrap();
        assert_eq!(all_menus, 8);
        // 21: user_roles retirada (con copia), menús conservados y nuevos, is_self.
        assert_eq!(
            laravel::db::query!("SELECT to_regclass('user_roles') IS NULL")
                .scalar::<bool>()
                .await?,
            Some(true)
        );
        assert_eq!(
            laravel::db::query!("SELECT count(*) FROM user_roles_archive")
                .scalar::<i64>()
                .await?,
            Some(8)
        );
        let flags: Vec<(String, bool)> = laravel::db::query!("SELECT key, is_self FROM menus ORDER BY id")
            .select()
            .await?
            .into_iter()
            .map(|r| (r.try_get("key").unwrap(), r.try_get("is_self").unwrap()))
            .collect();
        for (key, is_self) in &flags {
            assert_eq!(
                *is_self,
                matches!(key.as_str(), "dashboard" | "settings.security"),
                "{key}"
            );
        }
        // El admin global (y el otro global) quedan platform_admin en TODOS los menús, también tras ganar a su fila previa.
        for email in ["root@example.org", "root2@example.org"] {
            let count = laravel::db::query!(
                "SELECT count(*) FROM menu_user_access mua JOIN users u ON u.id = mua.user_id JOIN access_levels al ON al.id = mua.access_level_id \
                 WHERE u.email = {email} AND al.key = 'platform_admin'"
            )
            .scalar::<i64>()
            .await?
            .unwrap();
            assert_eq!(count, all_menus, "{email}");
        }
        // El super_admin de una institución: super_admin en todos los menús (gana a su concesión previa menor).
        let inst = laravel::db::query!(
            "SELECT count(*) FROM menu_user_access mua JOIN users u ON u.id = mua.user_id JOIN access_levels al ON al.id = mua.access_level_id \
             WHERE u.email = 'inst@example.org' AND al.key = 'super_admin'"
        )
        .scalar::<i64>()
        .await?
        .unwrap();
        assert_eq!(inst, all_menus);
        // Las concesiones de los demás se conservan tal cual.
        let kept = laravel::db::query!(
            "SELECT count(*) FROM menu_user_access mua JOIN users u ON u.id = mua.user_id JOIN menus m ON m.id = mua.menu_id JOIN access_levels al ON al.id = mua.access_level_id \
             WHERE (u.email, m.key, al.key) IN (('admin@example.org', 'settings.security', 'administrator'), ('reader@example.org', 'dashboard', 'reader'))"
        )
        .scalar::<i64>()
        .await?
        .unwrap();
        assert_eq!(kept, 2);
        // Institución obligatoria: nadie quedó sin ella, y el global sin institución pasó a la de arranque.
        let without = laravel::db::query!("SELECT count(*) FROM users WHERE institution_id IS NULL")
            .scalar::<i64>()
            .await?
            .unwrap();
        assert_eq!(without, 0);
        let boot = laravel::db::query!(
            "SELECT institution_id = (SELECT min(id) FROM institutions) FROM users WHERE email = 'root@example.org'"
        )
        .scalar::<bool>()
        .await?;
        assert_eq!(boot, Some(true));

        // Institución obligatoria derivada: el de plantel de la 2.ª institución la toma de él; el de plantel
        // inexistente pierde el plantel y va a la institución de arranque.
        let derived = laravel::db::query!(
            "SELECT u.institution_id = c.institution_id AND i.slug = 'otra' FROM users u JOIN campuses c ON c.id = u.campus_id JOIN institutions i ON i.id = u.institution_id WHERE u.email = 'orphan@example.org'"
        )
        .scalar::<bool>()
        .await?;
        assert_eq!(derived, Some(true));
        let ghost = laravel::db::query!(
            "SELECT campus_id IS NULL AND institution_id = (SELECT min(id) FROM institutions) FROM users WHERE email = 'ghost@example.org'"
        )
        .scalar::<bool>()
        .await?;
        assert_eq!(ghost, Some(true));
        // Quien autorizaba las rutas admin (administrator en settings.security) conserva el MISMO nivel en
        // settings.security-admin y sigue entrando por HTTP dentro de su alcance.
        let moved = laravel::db::query!(
            "SELECT al.key FROM menu_user_access mua JOIN users u ON u.id = mua.user_id JOIN menus m ON m.id = mua.menu_id JOIN access_levels al ON al.id = mua.access_level_id WHERE u.email = 'admin@example.org' AND m.key = 'settings.security-admin'"
        )
        .scalar::<String>()
        .await?;
        assert_eq!(moved.as_deref(), Some("administrator"));
        let reader_moved = laravel::db::query!(
            "SELECT count(*) FROM menu_user_access mua JOIN users u ON u.id = mua.user_id JOIN menus m ON m.id = mua.menu_id WHERE u.email = 'reader@example.org' AND m.key = 'settings.security-admin'"
        )
        .scalar::<i64>()
        .await?;
        assert_eq!(reader_moved, Some(0), "un reader nunca ganó acceso admin");

        // El admin del laboratorio sigue entrando y viendo todos los menús, como platform_admin.
        let hashed = laravel::hash::make(PASSWORD).await?;
        laravel::db::query!("UPDATE users SET password = {hashed}")
            .update()
            .await?;
        let session = signed_in(&app, "root@example.org").await;
        app.get("/api/me")
            .with_cookies_from(&session)
            .await
            .assert_ok()
            .assert_json(json!({ "max_level": { "key": "platform_admin" }, "two_factor": { "required": true } }));
        let menus = app.get("/api/me/menus").with_cookies_from(&session).await.json();
        let top: Vec<&str> = menus
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["key"].as_str().unwrap())
            .collect();
        assert_eq!(top, ["dashboard", "settings", "platform"]);
        let session = signed_in(&app, "admin@example.org").await;
        app.get("/api/admin/auth-events")
            .with_cookies_from(&session)
            .await
            .assert_ok();
        // El reader conserva lo suyo y nada más (no hay bypass por el rol retirado).
        let session = signed_in(&app, "reader@example.org").await;
        app.get("/api/admin/auth-events")
            .with_cookies_from(&session)
            .await
            .assert_forbidden();

        // Matriz completa nivel x mínimo sobre la base migrada.
        for (index, (level, priority)) in [
            ("reader", 10),
            ("operator", 20),
            ("administrator", 30),
            ("super_admin", 40),
            ("platform_admin", 50),
        ]
        .iter()
        .enumerate()
        {
            let id = user(&format!("matrix{index}@example.org"), level).await?;
            let context = AccessContext::load(id).await?;
            for (min, min_priority) in [
                ("reader", 10),
                ("operator", 20),
                ("administrator", 30),
                ("super_admin", 40),
                ("platform_admin", 50),
            ] {
                assert_eq!(
                    context.allows("settings.users", min),
                    *priority >= min_priority,
                    "{level} vs {min} (desde {priorities:?})"
                );
            }
        }
    }
    Ok(())
}
