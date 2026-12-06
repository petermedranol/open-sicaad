mod common;

use app::auth::seed::grant;
use common::*;
use laravel::testing::prelude::*;

// Reglas 5 y 17: TWO_FACTOR_REQUIRED (personalizado, validado al arrancar, inválido = deniega).

fn custom_app() -> Application {
    app::testing::configure()
        .with_env("TWO_FACTOR_REQUIRED", "operator:dashboard")
        .create()
}

fn inexistent_menu_app() -> Application {
    app::testing::configure()
        .with_env("TWO_FACTOR_REQUIRED", "administrator:no.existe")
        .create()
}

#[laravel::test(app = custom_app)]
async fn a_custom_rule_changes_who_needs_two_factor(app: Application) -> laravel::Result<()> {
    let op = bare("op@example.org", Some(0)).await?;
    grant(op, "dashboard", "operator").await?;
    let admin = bare("admin@example.org", Some(0)).await?;
    grant(admin, "settings.users", "administrator").await?; // ya NO obliga: la regla reemplaza al valor por defecto
    let session = signed_in(&app, "op@example.org").await;
    app.get("/api/auth/verify")
        .with_cookies_from(&session)
        .await
        .assert_forbidden()
        .assert_json(json!({ "code": "two_factor_required" }));
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_json(json!({ "two_factor": { "required": true } }));
    let session = signed_in(&app, "admin@example.org").await;
    app.get("/api/auth/verify")
        .with_cookies_from(&session)
        .await
        .assert_no_content();
    // platform_admin sigue obligado aunque la regla no lo nombre.
    let platform = bare("pl@example.org", None).await?;
    grant(platform, "platform.institutions", "platform_admin").await?;
    let session = signed_in(&app, "pl@example.org").await;
    app.get("/api/auth/verify")
        .with_cookies_from(&session)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn the_rule_is_validated_at_boot_format_levels_and_menus(_app: Application) -> laravel::Result<()> {
    use app::boot::check_two_factor_rules_with as check;
    let menus: Vec<String> = ["dashboard", "settings.users", "settings.accesses"]
        .iter()
        .map(|m| (*m).to_owned())
        .collect();
    // Válidos.
    for ok in [
        "super_admin:*,administrator:settings.users,administrator:settings.accesses",
        "operator:dashboard",
        "reader:*",
        "  administrator : settings.users , super_admin:* ",
        "",
    ] {
        assert!(check(ok, Some(&menus)).is_ok(), "{ok:?}");
    }
    // Formato.
    for bad in ["super_admin", "super_admin:", ":*", "super_admin:*,", "a:b:c:d"] {
        // `a:b:c:d` tiene nivel `a` desconocido; el resto, formato.
        let result = check(bad, Some(&menus));
        if bad == "super_admin:*," {
            assert!(result.is_ok(), "una coma final se tolera");
        } else {
            assert!(result.is_err(), "{bad:?} debía fallar");
        }
    }
    // Niveles y menús inexistentes.
    assert!(
        check("nadie:*", Some(&menus))
            .unwrap_err()
            .contains("nivel desconocido")
    );
    assert!(
        check("administrator:no.existe", Some(&menus))
            .unwrap_err()
            .contains("menú desconocido")
    );
    // Sin catálogo de menús (base sin migrar) no se comprueban los menús, pero sí formato y niveles.
    assert!(check("administrator:no.existe", None).is_ok());
    assert!(check("nadie:*", None).is_err());
    Ok(())
}

#[laravel::test]
async fn the_api_does_not_boot_with_an_invalid_rule(_app: Application) -> laravel::Result<()> {
    // Formato/nivel inválido y menú inexistente (con la base migrada): `boot` falla, la API no arranca.
    for builder in [
        app::testing::configure().with_env("TWO_FACTOR_REQUIRED", "esto-no-es-valido"),
        app::testing::configure().with_env("TWO_FACTOR_REQUIRED", "nadie:*"),
    ] {
        assert!(builder.create().boot().await.is_err());
    }
    assert!(inexistent_menu_app().boot().await.is_err());
    // El valor por defecto arranca.
    assert!(app::testing::create().boot().await.is_ok());
    Ok(())
}

// Regla 17: si no se puede validar contra el catálogo persistido, la API no arranca (salvo migraciones/pruebas).
#[laravel::test]
async fn an_unvalidatable_catalog_refuses_to_boot_unless_migrating(_app: Application) -> laravel::Result<()> {
    use app::boot::validate_against_catalog as decide;
    let rule = "administrator:settings.users";
    let menus = Some(vec!["settings.users".to_owned()]);
    // Catálogo disponible: se valida (menú existente / mal escrito).
    assert!(decide(rule, Ok(menus.clone()), false).is_ok());
    assert!(decide("administrator:settings.usres", Ok(menus.clone()), false).is_err());
    // Base caída o sin migrar: en modo servidor NO arranca (aunque la regla parezca bien)...
    assert!(
        decide(rule, Err("conexión rechazada".to_owned()), false)
            .unwrap_err()
            .contains("error al leer el catálogo")
    );
    assert!(decide(rule, Ok(None), false).unwrap_err().contains("falta migrar"));
    // ...y solo en modo tolerante (migrate, pruebas) se acepta, validando formato y niveles.
    assert!(decide(rule, Err("x".to_owned()), true).is_ok());
    assert!(decide(rule, Ok(None), true).is_ok());
    assert!(decide("nadie:*", Ok(None), true).is_err());
    Ok(())
}
