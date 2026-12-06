mod common;

use app::auth::access::{AccessContext, Campuses, Institutions, Manage, Scope, SelectorError, can_manage, target};
use app::auth::seed::{grant, grant_all};
use common::*;
use laravel::testing::prelude::*;

// Reglas 1–5, 13, 14, 16, 17 y 18: acceso por niveles por menú.

const LEVELS: [(&str, i32); 5] = [
    ("reader", 10),
    ("operator", 20),
    ("administrator", 30),
    ("super_admin", 40),
    ("platform_admin", 50),
];

#[laravel::test]
async fn level_requires_an_active_existing_menu_and_a_grant_and_self_menus_imply_reader(
    _app: Application,
) -> laravel::Result<()> {
    let id = bare("a@example.org", None).await?;
    // Regla 1: sin fila = None.
    assert_eq!(ctx(id).await.level("settings.users"), None);
    grant(id, "settings.users", "operator").await?;
    assert_eq!(ctx(id).await.level("settings.users").unwrap().key, "operator");
    // Menú inexistente o inactivo = None, aunque haya fila.
    assert_eq!(ctx(id).await.level("no.existe"), None);
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'settings.users'")
        .update()
        .await?;
    assert_eq!(ctx(id).await.level("settings.users"), None);
    // is_self: reader implícito sin fila; con fila manda la fila; inactivo = None.
    assert_eq!(ctx(id).await.level("dashboard").unwrap().key, "reader");
    assert_eq!(ctx(id).await.level("settings.security").unwrap().key, "reader");
    grant(id, "dashboard", "administrator").await?;
    assert_eq!(ctx(id).await.level("dashboard").unwrap().key, "administrator");
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'dashboard'")
        .update()
        .await?;
    assert_eq!(ctx(id).await.level("dashboard"), None);
    // Un menú que no es self no da nada sin fila.
    assert_eq!(ctx(id).await.level("settings.accesses"), None);
    Ok(())
}

#[laravel::test]
async fn priorities_are_spaced_and_comparison_is_by_priority(_app: Application) -> laravel::Result<()> {
    for (key, priority) in LEVELS {
        let actual = laravel::db::query!("SELECT priority FROM access_levels WHERE key = {key}")
            .scalar::<i32>()
            .await?;
        assert_eq!(actual, Some(priority), "{key}");
    }
    Ok(())
}

// Regla 2: matriz completa nivel x mínimo.
#[laravel::test]
async fn menu_access_matrix_every_level_against_every_minimum(_app: Application) -> laravel::Result<()> {
    for (index, (level, priority)) in LEVELS.iter().enumerate() {
        let id = user(&format!("m{index}@example.org"), level).await?;
        let context = ctx(id).await;
        for (min, min_priority) in LEVELS {
            assert_eq!(
                context.allows("settings.users", min),
                *priority >= min_priority,
                "{level} contra mínimo {min}"
            );
        }
        // Mínimo inventado o menú sin fila: se niega.
        assert!(!context.allows("settings.users", "inventado"));
        assert!(!context.allows("settings.accesses", "reader"));
        assert!(!context.allows("no.existe", "reader"));
    }
    Ok(())
}

#[laravel::test]
async fn menu_access_over_http_denies_by_default_and_has_no_global_role_bypass(
    app: Application,
) -> laravel::Result<()> {
    let path = "/api/admin/auth-events";
    let menu = "settings.security-admin";
    let levels = ["reader", "operator", "administrator"];
    for (index, level) in levels.iter().enumerate() {
        let id = bare(&format!("l{index}@example.org"), Some(0)).await?;
        grant(id, menu, level).await?;
    }
    let none = bare("none@example.org", Some(0)).await?;
    let _ = none;
    let admin = signed_in(&app, "l2@example.org").await;
    app.get(path).with_cookies_from(&admin).await.assert_ok();
    for email in ["l0@example.org", "l1@example.org", "none@example.org"] {
        let session = signed_in(&app, email).await;
        app.get(path).with_cookies_from(&session).await.assert_forbidden();
    }
    app.get(path).await.assert_unauthorized();

    // Menú inactivo: se niega a todos.
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'settings.security-admin'")
        .update()
        .await?;
    app.get(path).with_cookies_from(&admin).await.assert_forbidden();
    laravel::db::query!("UPDATE menus SET is_active = true WHERE key = 'settings.security-admin'")
        .update()
        .await?;

    // Sin bypass por rol global: un super_admin con 2FA que NO tiene concesión en el menú recibe 403.
    user("root@example.org", "super_admin").await?;
    let (_, _, root) = enroll_two_factor(&app, "root@example.org").await;
    app.get("/api/auth/verify")
        .with_cookies_from(&root)
        .await
        .assert_no_content();
    app.get(path).with_cookies_from(&root).await.assert_forbidden();
    // Con la concesión en el menú, pasa.
    let root_id = laravel::db::query!("SELECT id FROM users WHERE email = 'root@example.org'")
        .scalar::<i64>()
        .await?
        .unwrap();
    grant(root_id, menu, "super_admin").await?;
    app.get(path).with_cookies_from(&root).await.assert_ok();
    Ok(())
}

// Regla 3 y 16: alcance.
#[laravel::test]
async fn scope_has_the_three_cases_plus_no_campus_and_no_grant_is_empty(_app: Application) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let platform = bare("p@example.org", None).await?;
    grant_all(platform, "platform_admin").await?;
    let sup = bare("s@example.org", None).await?;
    grant(sup, "settings.users", "super_admin").await?;
    let admin = bare("a@example.org", Some(0)).await?;
    grant(admin, "settings.users", "administrator").await?;
    let no_campus = bare("n@example.org", None).await?;
    grant(no_campus, "settings.users", "administrator").await?;
    let no_grant = bare("g@example.org", Some(0)).await?;

    let menu = "settings.users";
    assert_eq!(
        ctx(platform).await.scope(menu),
        Scope {
            institutions: Institutions::All,
            campuses: Campuses::All
        }
    );
    assert_eq!(
        ctx(sup).await.scope(menu),
        Scope {
            institutions: Institutions::One(institution),
            campuses: Campuses::All
        }
    );
    assert_eq!(
        ctx(admin).await.scope(menu),
        Scope {
            institutions: Institutions::One(institution),
            campuses: Campuses::One(a)
        }
    );
    // Usuario sin plantel con nivel < super_admin: no ve nada.
    assert_eq!(
        ctx(no_campus).await.scope(menu),
        Scope {
            institutions: Institutions::One(institution),
            campuses: Campuses::None
        }
    );
    assert!(!ctx(no_campus).await.scope(menu).allows(institution, Some(a)));
    // Sin concesión en el menú (aunque lo tenga en otro) = vacío, jamás "sin filtro".
    assert_eq!(ctx(no_grant).await.scope(menu), Scope::EMPTY);
    assert_eq!(ctx(admin).await.scope("settings.accesses"), Scope::EMPTY);
    // El alcance es por menú: super_admin aquí, reader allá.
    grant(sup, "settings.accesses", "reader").await?;
    assert_eq!(ctx(sup).await.scope("settings.accesses").campuses, Campuses::None);
    // Menú inactivo = vacío.
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'settings.users'")
        .update()
        .await?;
    assert_eq!(ctx(platform).await.scope(menu), Scope::EMPTY);

    // assert: 404 fuera del alcance.
    let scope = ctx(admin).await.scope("settings.users"); // vacío por el menú inactivo
    assert!(scope.assert(institution, Some(a)).is_err());
    laravel::db::query!("UPDATE menus SET is_active = true WHERE key = 'settings.users'")
        .update()
        .await?;
    let scope = ctx(admin).await.scope(menu);
    assert!(scope.assert(institution, Some(a)).is_ok());
    assert!(scope.assert(institution, Some(b)).is_err());
    assert!(scope.assert(institution, None).is_err());
    let (other, other_campus) = other_institution().await?;
    assert!(scope.assert(other, Some(other_campus)).is_err());
    Ok(())
}

#[laravel::test]
async fn scope_sql_binds_values_and_applies_the_same_filter(_app: Application) -> laravel::Result<()> {
    use app::auth::access::Bind;
    let (institution, a, _) = app::auth::seed::demo_institution().await?;
    let admin = bare("a@example.org", Some(0)).await?;
    grant(admin, "settings.users", "administrator").await?;
    let mut binds = Vec::new();
    let sql = ctx(admin)
        .await
        .scope("settings.users")
        .sql("u.institution_id", "u.campus_id", &mut binds);
    assert_eq!(sql, "(u.institution_id = $1 AND u.campus_id = $2)");
    assert_eq!(binds, vec![Bind::Int(institution), Bind::Int(a)]);
    let mut binds = Vec::new();
    assert_eq!(Scope::EMPTY.sql("x", "y", &mut binds), "(FALSE AND FALSE)");
    assert!(binds.is_empty());
    Ok(())
}

#[laravel::test]
async fn selectors_are_validated_against_the_scope(_app: Application) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let (other, other_campus) = other_institution().await?;
    let platform = bare("p@example.org", None).await?;
    grant_all(platform, "platform_admin").await?;
    let sup = bare("s@example.org", None).await?;
    grant(sup, "settings.users", "super_admin").await?;
    let admin = bare("a@example.org", Some(0)).await?;
    grant(admin, "settings.users", "administrator").await?;
    let menu = "settings.users";

    // platform_admin: institution_id y campus_id (del plantel de esa institución).
    let scope = ctx(platform).await.scope(menu);
    let narrowed = scope.select(Some(other), Some(other_campus)).await?.unwrap();
    assert_eq!(
        narrowed,
        Scope {
            institutions: Institutions::One(other),
            campuses: Campuses::One(other_campus)
        }
    );
    assert_eq!(
        scope.select(Some(institution), Some(other_campus)).await?,
        Err(SelectorError::OutOfScope)
    );
    assert_eq!(scope.select(Some(999_999), None).await?, Err(SelectorError::OutOfScope));
    assert_eq!(scope.select(None, None).await?.unwrap(), scope);
    // Valores no válidos: 422.
    assert_eq!(scope.select(Some(0), None).await?, Err(SelectorError::Invalid));
    assert_eq!(scope.select(None, Some(-3)).await?, Err(SelectorError::Invalid));

    // super_admin: `institution_id` es solo de platform_admin (422 aunque sea la propia); `campus_id` sí, dentro
    // de su institución (uno ajeno: 404).
    let scope = ctx(sup).await.scope(menu);
    assert_eq!(scope.select(Some(other), None).await?, Err(SelectorError::Invalid));
    assert_eq!(
        scope.select(Some(institution), None).await?,
        Err(SelectorError::Invalid)
    );
    assert_eq!(scope.select(None, None).await?.unwrap(), scope);
    assert_eq!(scope.select(None, Some(b)).await?.unwrap().campuses, Campuses::One(b));
    assert_eq!(
        scope.select(None, Some(other_campus)).await?,
        Err(SelectorError::OutOfScope)
    );

    // administrator de plantel: ningún selector (nivel insuficiente = 422, incluso con su propio plantel).
    let scope = ctx(admin).await.scope(menu);
    assert_eq!(scope.select(None, Some(a)).await?, Err(SelectorError::Invalid));
    assert_eq!(scope.select(None, Some(b)).await?, Err(SelectorError::Invalid));
    assert_eq!(
        scope.select(Some(institution), None).await?,
        Err(SelectorError::Invalid)
    );
    assert_eq!(scope.select(Some(other), None).await?, Err(SelectorError::Invalid));
    // Sin alcance, cualquier selector se rechaza.
    assert_eq!(
        Scope::EMPTY.select(Some(institution), None).await?,
        Err(SelectorError::Invalid)
    );
    assert_eq!(Scope::EMPTY.select(None, Some(a)).await?, Err(SelectorError::Invalid));
    Ok(())
}

// Reglas 4 y 13: jerarquía por nivel máximo del objetivo en cualquier menú (también inactivos).
#[laravel::test]
async fn can_manage_compares_with_the_targets_maximum_level_anywhere(_app: Application) -> laravel::Result<()> {
    let actor = campus_user("actor@example.org", "administrator", 0).await?;
    let reader = campus_user("reader@example.org", "reader", 0).await?;
    let equal = campus_user("equal@example.org", "administrator", 0).await?;
    let higher = campus_user("higher@example.org", "super_admin", 0).await?;
    let hidden_high = campus_user("hidden@example.org", "reader", 0).await?;
    grant(hidden_high, "dashboard", "super_admin").await?; // más alto en OTRO menú
    let inactive_high = campus_user("inactive@example.org", "reader", 0).await?;
    grant(inactive_high, "platform.institutions", "platform_admin").await?;
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'platform.institutions'")
        .update()
        .await?;
    let other_campus = campus_user("b@example.org", "reader", 1).await?;
    let foreign = foreign_user("f@example.org", "reader").await?;
    let sup = bare("sup@example.org", None).await?;
    grant(sup, "settings.users", "super_admin").await?;
    let outsider = bare("out@example.org", Some(0)).await?; // sin concesión: alcance vacío

    let actor_ctx = ctx(actor).await;
    let manage = |ctx: &AccessContext, t| {
        let ctx = ctx.clone();
        async move { can_manage(&ctx, &target(t).await.unwrap().unwrap(), "settings.users") }
    };
    assert_eq!(manage(&actor_ctx, reader).await, Manage::Allowed);
    assert_eq!(manage(&actor_ctx, equal).await, Manage::Allowed);
    assert_eq!(manage(&actor_ctx, higher).await, Manage::Forbidden);
    // Regla 13: gana el nivel máximo en CUALQUIER menú, incluidos los inactivos.
    assert_eq!(manage(&actor_ctx, hidden_high).await, Manage::Forbidden);
    assert_eq!(manage(&actor_ctx, inactive_high).await, Manage::Forbidden);
    // Fuera de alcance: 404, no 403 (otro plantel, otra institución).
    assert_eq!(manage(&actor_ctx, other_campus).await, Manage::NotFound);
    assert_eq!(manage(&actor_ctx, foreign).await, Manage::NotFound);
    // super_admin: todos los planteles de su institución, pero no la otra.
    let sup_ctx = ctx(sup).await;
    assert_eq!(manage(&sup_ctx, other_campus).await, Manage::Allowed);
    assert_eq!(manage(&sup_ctx, higher).await, Manage::Allowed);
    assert_eq!(manage(&sup_ctx, foreign).await, Manage::NotFound);
    // Sin concesión en el menú: alcance vacío, 404.
    assert_eq!(manage(&ctx(outsider).await, reader).await, Manage::NotFound);
    Ok(())
}

// Reglas 5 y 17: 2FA requerido por cada combinación de D15 y por TWO_FACTOR_REQUIRED.
#[laravel::test]
async fn two_factor_is_required_for_each_combination_of_d15(_app: Application) -> laravel::Result<()> {
    const DEFAULT: &str = "super_admin:*,administrator:settings.users,administrator:settings.accesses";
    let cases: [(&str, &str, bool); 12] = [
        ("platform_admin", "dashboard", true),
        ("platform_admin", "settings.security-admin", true),
        ("super_admin", "dashboard", true),
        ("super_admin", "settings.security-admin", true),
        ("administrator", "settings.users", true),
        ("administrator", "settings.accesses", true),
        ("administrator", "settings.security-admin", false),
        ("administrator", "platform.institutions", false),
        ("operator", "settings.users", false),
        ("reader", "settings.users", false),
        ("reader", "dashboard", false),
        ("operator", "settings.accesses", false),
    ];
    for (index, (level, menu, required)) in cases.iter().enumerate() {
        let id = bare(&format!("c{index}@example.org"), Some(0)).await?;
        grant(id, menu, level).await?;
        assert_eq!(
            ctx(id).await.two_factor_required(DEFAULT),
            *required,
            "{level} en {menu}"
        );
    }
    // Sin concesiones: no se exige.
    let none = bare("none@example.org", Some(0)).await?;
    assert!(!ctx(none).await.two_factor_required(DEFAULT));

    // TWO_FACTOR_REQUIRED personalizado: `nivel:menu|*`; platform_admin no es configurable (siempre).
    let op = bare("op@example.org", Some(0)).await?;
    grant(op, "dashboard", "operator").await?;
    assert!(!ctx(op).await.two_factor_required(DEFAULT));
    assert!(ctx(op).await.two_factor_required("operator:dashboard"));
    assert!(ctx(op).await.two_factor_required("operator:*"));
    assert!(!ctx(op).await.two_factor_required("operator:settings.users"));
    assert!(ctx(op).await.two_factor_required("reader:dashboard")); // operator >= reader
    let platform = bare("pl@example.org", None).await?;
    grant(platform, "platform.institutions", "platform_admin").await?;
    assert!(ctx(platform).await.two_factor_required(""));
    // Configuración ilegible = exigir.
    assert!(ctx(none).await.two_factor_required("esto-no-es-valido"));
    Ok(())
}

#[laravel::test]
async fn two_factor_counts_grants_on_inactive_menus(_app: Application) -> laravel::Result<()> {
    const DEFAULT: &str = "super_admin:*,administrator:settings.users,administrator:settings.accesses";
    let id = bare("i@example.org", Some(0)).await?;
    grant(id, "settings.accesses", "administrator").await?;
    grant(id, "platform.institutions", "platform_admin").await?;
    laravel::db::query!(
        "UPDATE menus SET is_active = false WHERE key IN ('settings.accesses', 'platform.institutions')"
    )
    .update()
    .await?;
    let context = ctx(id).await;
    // El menú inactivo no da nivel...
    assert_eq!(context.level("platform.institutions"), None);
    // ...pero la concesión persistida sigue obligando al 2FA.
    assert!(context.two_factor_required(DEFAULT));
    let only_admin = bare("j@example.org", Some(0)).await?;
    grant(only_admin, "settings.accesses", "administrator").await?;
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'settings.accesses'")
        .update()
        .await?;
    assert!(ctx(only_admin).await.two_factor_required(DEFAULT));
    // max_level también cuenta las concesiones en menús inactivos (solo para mostrar).
    assert_eq!(ctx(id).await.max_level().unwrap().key, "platform_admin");
    Ok(())
}

// Regla 17: un error de consulta = denegar (menú y 2FA), nunca abrir; también con el 2FA ya satisfecho.
#[laravel::test]
async fn a_query_error_while_loading_access_denies_even_with_two_factor_satisfied(
    app: Application,
) -> laravel::Result<()> {
    let id = bare("ok@example.org", Some(0)).await?;
    grant(id, "settings.security-admin", "administrator").await?;
    let session = signed_in(&app, "ok@example.org").await;
    app.get("/api/admin/auth-events")
        .with_cookies_from(&session)
        .await
        .assert_ok();
    let id2 = bare("ok2@example.org", Some(0)).await?;
    grant(id2, "settings.security-admin", "administrator").await?;
    let (_, _, with_2fa) = enroll_two_factor(&app, "ok2@example.org").await;
    app.get("/api/auth/verify")
        .with_cookies_from(&with_2fa)
        .await
        .assert_no_content();
    // Rompe la consulta del contexto (DDL transaccional: se deshace con la prueba).
    laravel::db::query!("ALTER TABLE menus RENAME TO menus_roto")
        .statement()
        .await?;
    for session in [&session, &with_2fa] {
        app.get("/api/admin/auth-events")
            .with_cookies_from(session)
            .await
            .assert_forbidden();
        app.get("/api/auth/verify")
            .with_cookies_from(session)
            .await
            .assert_forbidden();
    }
    Ok(())
}

// Regla 16: los menús is_self dan visibilidad, NUNCA alcance de datos.
#[laravel::test]
async fn self_menus_give_visibility_but_no_data_scope(_app: Application) -> laravel::Result<()> {
    let one = bare("one@example.org", Some(0)).await?;
    let two = bare("two@example.org", Some(0)).await?;
    for id in [one, two] {
        let context = ctx(id).await;
        assert_eq!(context.level("dashboard").unwrap().key, "reader"); // visible
        assert_eq!(context.scope("dashboard"), Scope::EMPTY); // pero sin alcance
        assert_eq!(context.scope("settings.security"), Scope::EMPTY);
        assert!(!context.scope("dashboard").allows(1, None));
    }
    // Con una concesión persistida sí hay alcance.
    grant(one, "dashboard", "reader").await?;
    assert_ne!(ctx(one).await.scope("dashboard"), Scope::EMPTY);
    assert_eq!(ctx(two).await.scope("dashboard"), Scope::EMPTY);
    Ok(())
}

// Regla 18: un solo contexto por petición; las escrituras no se fían de él.
#[laravel::test]
async fn the_access_context_is_loaded_once_per_request_and_writes_reload_it(_app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "administrator").await?;
    let first = app::auth::access::current(id).await?;
    grant(id, "settings.users", "reader").await?;
    let second = app::auth::access::current(id).await?;
    // Memoizado: la misma Arc (una sola consulta por petición) aunque la base ya cambió...
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    assert_eq!(second.level("settings.users").unwrap().key, "administrator");
    // ...mientras que una carga nueva (lo que hacen las escrituras en su transacción) ve lo vigente.
    assert_eq!(ctx(id).await.level("settings.users").unwrap().key, "reader");
    Ok(())
}

// Regla 16: institución obligatoria y plantel de la institución.
#[laravel::test]
async fn users_need_an_institution_and_the_campus_must_belong_to_it(_app: Application) -> laravel::Result<()> {
    let (_, campus, _) = app::auth::seed::demo_institution().await?;
    let (other, _) = other_institution().await?;
    let mut tx_safe = Vec::new();
    // NOT NULL.
    let nullable = laravel::db::query!(
        "SELECT is_nullable = 'YES' FROM information_schema.columns WHERE table_name = 'users' AND column_name = 'institution_id'"
    )
    .scalar::<bool>()
    .await?
    .unwrap();
    assert!(!nullable);
    // Validación en el servicio...
    tx_safe.push(
        app::auth::seed::create_user(app::auth::seed::NewUser {
            email: "x@example.org",
            name: "X",
            password: PASSWORD,
            institution_id: other,
            campus_id: Some(campus),
        })
        .await
        .is_err(),
    );
    assert!(tx_safe.into_iter().all(|failed| failed));
    // ...y a nivel de base de datos (FK compuesta), como última sentencia (un error aborta la transacción de la prueba).
    let direct = laravel::db::query!(
        "INSERT INTO users (institution_id, campus_id, name, email, password) VALUES ({other}, {campus}, 'X', 'y@example.org', 'x')"
    )
    .insert()
    .await;
    assert!(direct.is_err());
    let _ = other_institution;
    Ok(())
}
