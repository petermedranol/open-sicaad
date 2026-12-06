mod common;

use common::*;
use laravel::testing::prelude::*;

// Reglas 21–22 y auth_version.

#[laravel::test]
async fn inactive_users_are_rejected_on_every_request_and_their_sessions_deleted(
    app: Application,
) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let first = signed_in(&app, "a@example.org").await;
    let second = signed_in(&app, "a@example.org").await;
    app.get("/api/me").with_cookies_from(&first).await.assert_ok();
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();

    // Desactivar desde la app: borra sesiones, incrementa auth_version y audita.
    app::auth::users::deactivate(id, None).await?;
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) FROM sessions WHERE user_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await?,
        Some(version + 1)
    );
    assert_eq!(audit_count("user_deactivated").await, 1);
    app.get("/api/me").with_cookies_from(&first).await.assert_unauthorized();
    app.get("/api/me")
        .with_cookies_from(&second)
        .await
        .assert_unauthorized();
    login(&app, "a@example.org", PASSWORD).await.assert_status(422);
    Ok(())
}

#[laravel::test]
async fn deactivation_by_a_plain_update_still_stops_an_open_session(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {id}")
        .update()
        .await?;
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn sessions_list_uses_public_ids_and_can_be_revoked(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let other_user = user("b@example.org", "reader").await?;
    let mine = signed_in(&app, "a@example.org").await;
    let second = app
        .post("/api/auth/login")
        .header(
            "user-agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120.0 Safari/537.36",
        )
        .json(json!({ "email": "a@example.org", "password": PASSWORD }))
        .await;
    let theirs = signed_in(&app, "b@example.org").await;

    let list = app.get("/api/me/sessions").with_cookies_from(&mine).await;
    list.assert_ok().assert_json_count(2);
    let rows = list.json();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.iter().filter(|r| r["is_current"] == true).count(), 1);
    assert!(rows.iter().any(|r| r["browser"] == "Chrome en Windows"));
    // El id real de la sesión nunca sale.
    let real_ids = laravel::db::query!("SELECT id FROM sessions WHERE user_id = {id}")
        .select_as::<String>()
        .await?;
    for real in &real_ids {
        assert!(!list.text().contains(real.as_str()));
    }
    let other_public = rows.iter().find(|r| r["is_current"] == false).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // No se puede tocar la sesión de otra persona ni una inexistente.
    let their_public = app::auth::sessions::list(other_user, "x").await?[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    app.delete(format!("/api/me/sessions/{their_public}"))
        .with_cookies_from(&mine)
        .await
        .assert_not_found();
    app.delete("/api/me/sessions/no-existe")
        .with_cookies_from(&mine)
        .await
        .assert_not_found();
    app.get("/api/me").with_cookies_from(&theirs).await.assert_ok();

    app.delete(format!("/api/me/sessions/{other_public}"))
        .with_cookies_from(&mine)
        .await
        .assert_no_content();
    app.get("/api/me")
        .with_cookies_from(&second)
        .await
        .assert_unauthorized();
    app.get("/api/me").with_cookies_from(&mine).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn closing_all_other_sessions_needs_the_password_and_bumps_auth_version(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let mine = signed_in(&app, "a@example.org").await;
    let other = signed_in(&app, "a@example.org").await;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();

    app.delete("/api/me/sessions")
        .with_cookies_from(&mine)
        .json(json!({ "password": "incorrecta-1234" }))
        .await
        .assert_status(422);
    app.get("/api/me").with_cookies_from(&other).await.assert_ok();
    app.delete("/api/me/sessions")
        .with_cookies_from(&mine)
        .json(json!({ "password": PASSWORD }))
        .await
        .assert_no_content();
    assert_eq!(
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await?,
        Some(version + 1)
    );
    app.get("/api/me").with_cookies_from(&other).await.assert_unauthorized();
    app.get("/api/me").with_cookies_from(&mine).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn changing_the_password_keeps_the_current_session_and_drops_the_rest(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let mine = signed_in(&app, "a@example.org").await;
    let other = signed_in(&app, "a@example.org").await;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();
    let new_password = "Otra-clave-segura-9";

    app.put("/api/me/password")
        .with_cookies_from(&mine)
        .json(json!({ "current_password": "incorrecta-1234", "password": new_password, "password_confirmation": new_password }))
        .await
        .assert_status(422);
    let changed = app
        .put("/api/me/password")
        .with_cookies_from(&mine)
        .json(json!({ "current_password": PASSWORD, "password": new_password, "password_confirmation": new_password }))
        .await;
    changed.assert_no_content();
    assert_eq!(
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await?,
        Some(version + 1)
    );
    app.get("/api/me").with_cookies_from(&other).await.assert_unauthorized();
    app.get("/api/me").with_cookies_from(&changed).await.assert_ok();
    login(&app, "a@example.org", new_password).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn a_session_with_a_stale_auth_version_is_invalidated(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;
    laravel::db::query!("UPDATE users SET auth_version = auth_version + 1 WHERE id = {id}")
        .update()
        .await?;
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_unauthorized();
    assert_eq!(audit_count("session_invalidated").await, 1);
    Ok(())
}

#[laravel::test]
async fn me_and_menus_follow_the_contract(app: Application) -> laravel::Result<()> {
    let id = bare("a@example.org", Some(0)).await?;
    app::auth::seed::grant(id, "dashboard", "administrator").await?;
    app::auth::seed::grant(id, "settings.security", "administrator").await?;
    let session = signed_in(&app, "a@example.org").await;
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_json(json!({
            "user": { "email": "a@example.org" },
            "max_level": { "key": "administrator", "name": "Administrador" },
            "institution": { "name": "Institución Demo" },
            "campus": { "code": "A" },
            "two_factor": { "enabled": false, "required": false, "satisfied": false },
        }));
    let menus = app.get("/api/me/menus").with_cookies_from(&session).await;
    menus.assert_ok().assert_json(json!([
        { "key": "dashboard", "level": "administrator", "children": [] },
        { "key": "settings", "level": null, "children": [ { "key": "settings.security", "level": "administrator", "children": [] } ] },
    ]));
    app.get("/api/me").await.assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn the_scheduled_prune_removes_only_stale_rows(_app: Application) -> laravel::Result<()> {
    let old = app::auth::throttle::ts(app::auth::throttle::now_secs() - 3 * 24 * 3600);
    laravel::db::query!("INSERT INTO login_throttles (scope, key, failures, window_started_at, last_failure_at) VALUES ('ip', 'viejo', 1, {old}, {old})")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO login_throttles (scope, key, failures, window_started_at, last_failure_at) VALUES ('ip', 'reciente', 1, now(), now())")
        .insert()
        .await?;
    app::auth::maintenance::prune().await?;
    let keys = laravel::db::query!("SELECT key FROM login_throttles")
        .select_as::<String>()
        .await?;
    assert_eq!(keys, vec!["reciente".to_owned()]);
    Ok(())
}

#[laravel::test]
async fn any_deactivation_revokes_sessions_even_after_a_direct_reactivation(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();

    // UPDATE directo (sin pasar por la app): desactivar y reactivar.
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {id}")
        .update()
        .await?;
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) FROM sessions WHERE user_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    laravel::db::query!("UPDATE users SET is_active = true WHERE id = {id}")
        .update()
        .await?;
    assert_eq!(
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await?,
        Some(version + 2)
    );
    assert_eq!(
        audit_count("user_deactivated").await,
        1,
        "el trigger audita la desactivación"
    );

    // La cookie anterior sigue rechazada tras reactivar; entrar de nuevo funciona.
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_unauthorized();
    login(&app, "a@example.org", PASSWORD).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn a_reactivated_users_old_session_is_rejected_by_the_safety_net(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;
    // Se simula una reactivación que no tocó la versión (p. ej. el trigger deshabilitado): la sesión
    // conserva el sello viejo, así que el middleware la rechaza al ver otra auth_version.
    laravel::db::query!("ALTER TABLE users DISABLE TRIGGER users_guard_activation")
        .statement()
        .await?;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {id}")
        .update()
        .await?;
    laravel::db::query!("UPDATE users SET is_active = true, auth_version = auth_version + 1 WHERE id = {id}")
        .update()
        .await?;
    laravel::db::query!("ALTER TABLE users ENABLE TRIGGER users_guard_activation")
        .statement()
        .await?;
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_unauthorized();
    Ok(())
}
