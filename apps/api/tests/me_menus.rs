mod common;

use app::auth::seed::{grant, grant_all};
use common::*;
use laravel::testing::prelude::*;
use serde_json::Value;

// Reglas 6 y 7: /api/me (max_level, 2FA) y /api/me/menus (árbol con nivel, is_self, padres con hijos visibles).

fn keys(nodes: &Value) -> Vec<String> {
    nodes
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["key"].as_str().unwrap().to_owned())
        .collect()
}

fn node<'a>(nodes: &'a Value, key: &str) -> &'a Value {
    nodes
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["key"] == key)
        .unwrap_or_else(|| panic!("falta {key}"))
}

#[laravel::test]
async fn me_has_max_level_instead_of_access_level_and_two_factor_follows_the_new_rule(
    app: Application,
) -> laravel::Result<()> {
    let id = bare("a@example.org", Some(0)).await?;
    grant(id, "settings.users", "operator").await?;
    grant(id, "dashboard", "administrator").await?;
    let session = signed_in(&app, "a@example.org").await;
    let me = app.get("/api/me").with_cookies_from(&session).await;
    me.assert_ok().assert_json(json!({
        "user": { "email": "a@example.org" },
        "max_level": { "key": "administrator", "name": "Administrador" },
        "institution": { "name": "Institución Demo" },
        "campus": { "code": "A" },
        "two_factor": { "enabled": false, "required": false, "satisfied": false },
    }));
    assert!(me.json().get("access_level").is_none(), "access_level ya no existe");

    // Sin concesiones: max_level null.
    bare("none@example.org", None).await?;
    let none = signed_in(&app, "none@example.org").await;
    let me = app.get("/api/me").with_cookies_from(&none).await;
    me.assert_ok();
    assert!(me.json()["max_level"].is_null());
    assert_eq!(me.json()["two_factor"]["required"], false);

    // 2FA requerido: administrator en settings.users, super_admin en cualquiera, platform_admin siempre
    // (también con la concesión en un menú inactivo).
    for (email, menu, level, required) in [
        ("r1@example.org", "settings.users", "administrator", true),
        ("r2@example.org", "dashboard", "super_admin", true),
        ("r3@example.org", "platform.institutions", "platform_admin", true),
        ("r4@example.org", "settings.security-admin", "administrator", false),
    ] {
        let id = bare(email, Some(0)).await?;
        grant(id, menu, level).await?;
        let session = signed_in(&app, email).await;
        app.get("/api/me")
            .with_cookies_from(&session)
            .await
            .assert_json(json!({ "two_factor": { "required": required } }));
    }
    let id = bare("inactive@example.org", None).await?;
    grant(id, "platform.institutions", "platform_admin").await?;
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'platform.institutions'")
        .update()
        .await?;
    let session = signed_in(&app, "inactive@example.org").await;
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_json(json!({ "two_factor": { "required": true }, "max_level": { "key": "platform_admin" } }));
    Ok(())
}

#[laravel::test]
async fn menus_tree_has_levels_self_menus_and_hides_parents_without_visible_children(
    app: Application,
) -> laravel::Result<()> {
    // Sin concesiones: solo los menús is_self (con reader implícito); `platform` no tiene hijos visibles.
    bare("none@example.org", Some(0)).await?;
    let session = signed_in(&app, "none@example.org").await;
    let tree = app.get("/api/me/menus").with_cookies_from(&session).await.json();
    assert_eq!(keys(&tree), ["dashboard", "settings"]);
    assert_eq!(node(&tree, "dashboard")["is_self"], true);
    assert_eq!(node(&tree, "dashboard")["level"], "reader");
    let settings = node(&tree, "settings");
    assert!(settings["level"].is_null() && settings["is_self"] == false);
    assert_eq!(keys(&settings["children"]), ["settings.security"]);
    let security = node(&settings["children"], "settings.security");
    assert_eq!(
        (security["level"].as_str(), security["is_self"].as_bool()),
        (Some("reader"), Some(true))
    );
    for field in ["key", "label", "icon", "route", "level", "is_self", "children"] {
        assert!(security.get(field).is_some(), "falta {field}");
    }

    // Con concesiones: aparecen los menús con su nivel y el padre `platform` por su hijo.
    let id = bare("b@example.org", Some(0)).await?;
    grant(id, "settings.users", "operator").await?;
    grant(id, "settings.security-admin", "administrator").await?;
    grant(id, "platform.institutions", "platform_admin").await?;
    let session = signed_in(&app, "b@example.org").await;
    let tree = app.get("/api/me/menus").with_cookies_from(&session).await.json();
    assert_eq!(keys(&tree), ["dashboard", "settings", "platform"]);
    assert_eq!(
        keys(&node(&tree, "settings")["children"]),
        ["settings.security", "settings.security-admin", "settings.users"]
    );
    assert_eq!(
        node(&node(&tree, "settings")["children"], "settings.users")["level"],
        "operator"
    );
    assert_eq!(
        node(&node(&tree, "platform")["children"], "platform.institutions")["level"],
        "platform_admin"
    );

    // Menú inactivo: desaparece (y su padre si se queda sin hijos visibles).
    laravel::db::query!("UPDATE menus SET is_active = false WHERE key = 'platform.institutions'")
        .update()
        .await?;
    let tree = app.get("/api/me/menus").with_cookies_from(&session).await.json();
    assert_eq!(keys(&tree), ["dashboard", "settings"]);

    // Con super_admin en todos los menús se ven todos los activos (`platform` tiene concesión propia y su hijo
    // inactivo no aparece; al reactivarlo vuelve).
    let sup = bare("s@example.org", None).await?;
    grant_all(sup, "super_admin").await?;
    let session = signed_in(&app, "s@example.org").await;
    let tree = app.get("/api/me/menus").with_cookies_from(&session).await.json();
    assert_eq!(keys(&tree), ["dashboard", "settings", "platform"]);
    assert_eq!(keys(&node(&tree, "settings")["children"]).len(), 4);
    assert!(node(&tree, "platform")["children"].as_array().unwrap().is_empty());
    laravel::db::query!("UPDATE menus SET is_active = true WHERE key = 'platform.institutions'")
        .update()
        .await?;
    let tree = app.get("/api/me/menus").with_cookies_from(&session).await.json();
    assert_eq!(keys(&node(&tree, "platform")["children"]), ["platform.institutions"]);
    Ok(())
}
