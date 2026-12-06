mod common;

use common::*;
use laravel::testing::prelude::*;

#[laravel::test]
async fn preferences_start_empty_and_round_trip_replacing_the_whole_object(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;

    app.get("/api/me/preferences")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_exact_json(json!({ "preferences": {}, "updated_at": null }));

    let saved = app
        .put("/api/me/preferences")
        .with_cookies_from(&session)
        .json(json!({ "preferences": { "theme": "dark", "sidebar": { "collapsed": true }, "vacio": "" } }))
        .await;
    saved.assert_ok().assert_json_structure(json!(["updated_at"]));
    let updated_at = saved.json()["updated_at"].as_str().unwrap().to_owned();
    assert!(updated_at.ends_with('Z'), "ISO 8601: {updated_at}");

    app.get("/api/me/preferences")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_exact_json(json!({
            "preferences": { "theme": "dark", "sidebar": { "collapsed": true }, "vacio": "" },
            "updated_at": updated_at,
        }));

    // PUT reemplaza el objeto completo (no hace merge).
    app.put("/api/me/preferences")
        .with_cookies_from(&session)
        .json(json!({ "preferences": { "lang": "es" } }))
        .await
        .assert_ok();
    app.get("/api/me/preferences")
        .with_cookies_from(&session)
        .await
        .assert_json(json!({ "preferences": { "lang": "es" } }))
        .assert_json_missing_path("preferences.theme");
    Ok(())
}

#[laravel::test]
async fn preferences_enforce_size_depth_and_key_limits(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;
    let put = |body: serde_json::Value| {
        let (app, session) = (&app, &session);
        async move {
            app.put("/api/me/preferences")
                .with_cookies_from(session)
                .json(body)
                .await
        }
    };

    // Dentro de los límites: profundidad 5 y clave de 64 caracteres.
    put(json!({ "preferences": { "a": { "b": { "c": { "d": 1 } } }, "k".repeat(64): true } }))
        .await
        .assert_ok();
    // Profundidad 6.
    put(json!({ "preferences": { "a": { "b": { "c": { "d": { "e": 1 } } } } } }))
        .await
        .assert_status(422);
    // Clave de 65 caracteres (también anidada).
    put(json!({ "preferences": { "k".repeat(65): true } }))
        .await
        .assert_status(422);
    put(json!({ "preferences": { "a": { "k".repeat(65): true } } }))
        .await
        .assert_status(422);
    // Más de 16 KB serializado.
    put(json!({ "preferences": { "grande": "x".repeat(16 * 1024) } }))
        .await
        .assert_status(422);
    // No es un objeto / falta la clave.
    put(json!({ "preferences": [1, 2] })).await.assert_status(422);
    put(json!({ "preferences": "texto" })).await.assert_status(422);
    put(json!({ "otra": {} })).await.assert_status(422);
    // Nada inválido se guardó: sigue lo último válido.
    app.get("/api/me/preferences")
        .with_cookies_from(&session)
        .await
        .assert_json_path("preferences.a.b.c.d", 1);
    Ok(())
}

#[laravel::test]
async fn preferences_belong_to_their_owner_only(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    user("b@example.org", "reader").await?;
    let a = signed_in(&app, "a@example.org").await;
    let b = signed_in(&app, "b@example.org").await;
    app.put("/api/me/preferences")
        .with_cookies_from(&a)
        .json(json!({ "preferences": { "secreto": "de-a" } }))
        .await
        .assert_ok();

    app.get("/api/me/preferences")
        .with_cookies_from(&b)
        .await
        .assert_exact_json(json!({ "preferences": {}, "updated_at": null }));
    app.put("/api/me/preferences")
        .with_cookies_from(&b)
        .json(json!({ "preferences": { "x": 1 } }))
        .await
        .assert_ok();
    app.get("/api/me/preferences")
        .with_cookies_from(&a)
        .await
        .assert_json(json!({ "preferences": { "secreto": "de-a" } }));
    // Sin sesión: 401.
    app.get("/api/me/preferences").await.assert_unauthorized();
    app.put("/api/me/preferences")
        .json(json!({ "preferences": {} }))
        .await
        .assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn preferences_require_csrf_and_work_during_mandatory_two_factor_enrollment(
    app: Application,
) -> laravel::Result<()> {
    user("root@example.org", "super_admin").await?;
    let session = signed_in(&app, "root@example.org").await;
    // Sin token y desde otro sitio: 419.
    app.put("/api/me/preferences")
        .with_cookies_from(&session)
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "preferences": { "x": 1 } }))
        .await
        .assert_status(419);
    // super_admin sin 2FA (solo rutas de perfil): las preferencias son UI, no datos, y funcionan.
    app.get("/api/admin/auth-events")
        .with_cookies_from(&session)
        .await
        .assert_forbidden();
    app.put("/api/me/preferences")
        .with_cookies_from(&session)
        .json(json!({ "preferences": { "theme": "dark" } }))
        .await
        .assert_ok();
    app.get("/api/me/preferences")
        .with_cookies_from(&session)
        .await
        .assert_json(json!({ "preferences": { "theme": "dark" } }));
    Ok(())
}
