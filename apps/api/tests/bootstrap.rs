mod common;

use app::auth::bootstrap::{self, Bootstrap};
use common::*;
use laravel::testing::prelude::*;

// Regla 20 (sin concurrencia; la atomicidad real está en concurrency_access.rs) y datos iniciales del laboratorio.

#[laravel::test]
async fn the_first_platform_admin_gets_every_menu_and_a_second_run_does_nothing(
    app: Application,
) -> laravel::Result<()> {
    let institutions = laravel::db::query!("SELECT count(*) FROM institutions")
        .scalar::<i64>()
        .await?
        .unwrap();
    let result =
        bootstrap::create_first_platform_admin("Root@Example.org", "Raíz", Some("Universidad de Prueba")).await?;
    let Bootstrap::Created {
        institution_id,
        user_id,
        password,
    } = result
    else {
        panic!("{result:?}")
    };
    // Institución creada (slug) y usuario en ella; contraseña que cumple la política y permite entrar.
    assert_eq!(
        laravel::db::query!("SELECT slug FROM institutions WHERE id = {institution_id}")
            .scalar::<String>()
            .await?,
        Some("universidad-de-prueba".to_owned())
    );
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM institutions")
            .scalar::<i64>()
            .await?,
        Some(institutions + 1)
    );
    let row = laravel::db::query!("SELECT email, institution_id, campus_id FROM users WHERE id = {user_id}")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<String>("email")?, "root@example.org");
    assert_eq!(row.try_get::<i64>("institution_id")?, institution_id);
    assert_eq!(row.try_get::<Option<i64>>("campus_id")?, None);
    let granted = laravel::db::query!(
        "SELECT count(*) FROM menu_user_access mua JOIN access_levels al ON al.id = mua.access_level_id WHERE mua.user_id = {user_id} AND al.key = 'platform_admin'"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    assert_eq!(
        granted,
        laravel::db::query!("SELECT count(*) FROM menus")
            .scalar::<i64>()
            .await?
            .unwrap()
    );
    login(&app, "root@example.org", &password).await.assert_ok();
    // Queda auditado el alta (sin la contraseña).
    let audited =
        laravel::db::query!("SELECT changes::text FROM audit_logs WHERE entity_id = {user_id} AND action = 'created'")
            .scalar::<String>()
            .await?
            .unwrap();
    assert!(audited.contains("root@example.org") && !audited.contains(&password));

    // Con un platform_admin existente no se crea ninguno más: ni usuario ni institución.
    let users = laravel::db::query!("SELECT count(*) FROM users")
        .scalar::<i64>()
        .await?
        .unwrap();
    let again = bootstrap::create_first_platform_admin("otro@example.org", "Otro", Some("Otra Institución")).await?;
    assert_eq!(again, Bootstrap::AlreadyExists);
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM users")
            .scalar::<i64>()
            .await?,
        Some(users)
    );
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM institutions")
            .scalar::<i64>()
            .await?,
        Some(institutions + 1)
    );
    Ok(())
}

#[laravel::test]
async fn the_institution_is_reused_or_defaults_and_a_taken_email_changes_nothing(
    _app: Application,
) -> laravel::Result<()> {
    // Un correo ya en uso: nada se crea (ni institución).
    bare("taken@example.org", None).await?;
    let institutions = laravel::db::query!("SELECT count(*) FROM institutions")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(
        bootstrap::create_first_platform_admin("TAKEN@example.org", "X", Some("Nueva")).await?,
        Bootstrap::EmailTaken
    );
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM institutions")
            .scalar::<i64>()
            .await?,
        Some(institutions)
    );
    // Sin --institution: la primera existente (la demo sembrada), sin crear otra.
    let first = laravel::db::query!("SELECT min(id) FROM institutions")
        .scalar::<i64>()
        .await?
        .unwrap();
    let Bootstrap::Created { institution_id, .. } =
        bootstrap::create_first_platform_admin("a@example.org", "A", None).await?
    else {
        panic!("debía crearse")
    };
    assert_eq!(institution_id, first);
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM institutions")
            .scalar::<i64>()
            .await?,
        Some(institutions)
    );
    assert_eq!(
        bootstrap::slugify("  Ñandú — Instituto Técnico #1 "),
        "nandu-instituto-tecnico-1"
    );
    assert_eq!(bootstrap::slugify("***"), "institucion");
    Ok(())
}

#[laravel::test]
async fn the_console_command_is_idempotent_and_replaces_create_admin(app: Application) -> laravel::Result<()> {
    let output = app
        .command("open-sicaad:create-platform-admin --email=boss@example.org --name=Jefa --institution=Colegio")
        .await;
    output.assert_successful();
    let line = output
        .output()
        .lines()
        .find(|l| l.starts_with("boss@example.org "))
        .expect("imprime correo y contraseña")
        .to_owned();
    let password = line.split_whitespace().nth(1).unwrap().to_owned();
    login(&app, "boss@example.org", &password).await.assert_ok();
    let second = app
        .command("open-sicaad:create-platform-admin --email=boss2@example.org")
        .await;
    second.assert_successful();
    assert!(
        !second.output().contains("boss2@example.org "),
        "no debe crear otro ni imprimir contraseña"
    );
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM users WHERE email = 'boss2@example.org'")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    // El comando viejo ya no existe.
    app.command("open-sicaad:create-admin").await.assert_failed();
    Ok(())
}

#[laravel::test]
async fn seed_demo_creates_the_lab_users_with_their_levels_and_is_idempotent(app: Application) -> laravel::Result<()> {
    let first = app.command("open-sicaad:seed-demo").await;
    first.assert_successful();
    let created = first
        .output()
        .lines()
        .filter(|l| l.contains("@example.org ") && !l.contains("ya existe"))
        .count();
    assert_eq!(created, 4);
    let level_at = |email: &'static str, menu: &'static str| async move {
        laravel::db::query!(
            "SELECT al.key FROM menu_user_access mua JOIN users u ON u.id = mua.user_id JOIN menus m ON m.id = mua.menu_id \
             JOIN access_levels al ON al.id = mua.access_level_id WHERE u.email = {email} AND m.key = {menu}"
        )
        .scalar::<String>()
        .await
        .unwrap()
    };
    for menu in [
        "dashboard",
        "settings",
        "settings.security",
        "settings.security-admin",
        "settings.users",
        "settings.accesses",
        "platform",
        "platform.institutions",
    ] {
        assert_eq!(
            level_at("admin@example.org", menu).await.as_deref(),
            Some("platform_admin"),
            "{menu}"
        );
    }
    assert_eq!(
        level_at("administrator@example.org", "settings.users").await.as_deref(),
        Some("administrator")
    );
    assert_eq!(
        level_at("administrator@example.org", "settings.accesses")
            .await
            .as_deref(),
        Some("administrator")
    );
    assert_eq!(
        level_at("administrator@example.org", "platform.institutions").await,
        None
    );
    assert_eq!(
        level_at("reader@example.org", "settings.users").await.as_deref(),
        Some("reader")
    );
    assert_eq!(
        level_at("reader.b@example.org", "settings.users").await.as_deref(),
        Some("reader")
    );
    let campus = |email: &'static str| async move {
        laravel::db::query!("SELECT c.code FROM users u JOIN campuses c ON c.id = u.campus_id WHERE u.email = {email}")
            .scalar::<String>()
            .await
            .unwrap()
    };
    assert_eq!(campus("administrator@example.org").await.as_deref(), Some("A"));
    assert_eq!(campus("reader@example.org").await.as_deref(), Some("A"));
    assert_eq!(campus("reader.b@example.org").await.as_deref(), Some("B"));
    assert_eq!(campus("admin@example.org").await, None);

    let second = app.command("open-sicaad:seed-demo").await;
    second.assert_successful();
    // Idempotente: no imprime contraseñas nuevas ni duplica usuarios.
    assert!(!second.output().contains("@example.org "));
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM users WHERE email LIKE '%@example.org'")
            .scalar::<i64>()
            .await?,
        Some(4)
    );
    Ok(())
}

// Regla 20: seed-demo no crea otro platform_admin si ya existe uno; las semillas nunca tocan a un platform_admin.
#[laravel::test]
async fn seeds_never_create_or_touch_a_platform_admin_when_one_exists(app: Application) -> laravel::Result<()> {
    let Bootstrap::Created { user_id: boss, .. } =
        bootstrap::create_first_platform_admin("boss@example.org", "Jefa", Some("Colegio")).await?
    else {
        panic!("debía crearse")
    };
    // seed-demo: crea a los demás pero NO a admin@ (ya hay un platform_admin).
    let demo = app.command("open-sicaad:seed-demo").await;
    demo.assert_successful();
    assert!(!demo.output().contains("admin@example.org "));
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM users WHERE email = 'admin@example.org'")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        laravel::db::query!("SELECT count(*) FROM users WHERE email = 'administrator@example.org'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    // seed-e2e: un fixture cuyo correo es de un platform_admin NO se borra ni se recrea.
    let ana = bare("ana@example.org", Some(0)).await?;
    app::auth::seed::grant_all(ana, "platform_admin").await?;
    let e2e = app.command("open-sicaad:seed-e2e").await;
    e2e.assert_successful();
    let kept = laravel::db::query!(
        "SELECT count(*) FROM users u JOIN menu_user_access mua ON mua.user_id = u.id JOIN access_levels al ON al.id = mua.access_level_id \
         WHERE u.id = {ana} AND u.email = 'ana@example.org' AND al.key = 'platform_admin'"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    assert_eq!(
        kept,
        laravel::db::query!("SELECT count(*) FROM menus")
            .scalar::<i64>()
            .await?
            .unwrap()
    );
    // Los demás fixtures sí se crean y el platform_admin de arranque sigue intacto y activo.
    for email in ["twofa@example.org", "super@example.org"] {
        assert_eq!(
            laravel::db::query!("SELECT count(*) FROM users WHERE email = {email}")
                .scalar::<i64>()
                .await?,
            Some(1),
            "{email}"
        );
    }
    assert_eq!(
        laravel::db::query!("SELECT is_active FROM users WHERE id = {boss}")
            .scalar::<bool>()
            .await?,
        Some(true)
    );
    Ok(())
}
