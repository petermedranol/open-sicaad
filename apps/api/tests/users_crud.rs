//! CRUD de usuarios (docs/users/03), organizado por regla: 2 (alcance/jerarquía), 4 (crear), 5 (editar),
//! 12 (`can` en el contrato) y detalle. Todo por HTTP.
mod common;

use app::jobs::SendInvitation;
use common::*;
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

// ---- Regla 4: crear --------------------------------------------------------------------------------------

#[laravel::test]
async fn an_operator_creates_a_pending_user_without_password_and_queues_the_invitation(
    app: Application,
) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let (campus_a, _) = campus_ids().await;
    let queue = queue::fake();
    let response = http_post(
        &app,
        "/api/users",
        &session,
        json!({ "name": "  Nueva Persona ", "email": " Nueva@Example.ORG ", "campus_id": campus_a }),
    )
    .await;
    response.assert_status(201);
    let body = response.json();
    let user = &body["user"];
    assert_eq!(user["name"], "Nueva Persona");
    assert_eq!(user["email"], "nueva@example.org");
    assert_eq!(user["status"], "invited");
    assert_eq!(user["campus"]["id"], campus_a);
    assert!(user["last_login_at"].is_null());
    // Sin contraseña, con `invited_at`, y la invitación encolada.
    let id = user["id"].as_i64().unwrap();
    let row = laravel::db::query!(
        "SELECT password IS NULL AS empty, invited_at IS NOT NULL AS invited FROM users WHERE id = {id}"
    )
    .select_one()
    .await?
    .unwrap();
    assert!(row.try_get::<bool>("empty")? && row.try_get::<bool>("invited")?);
    queue.assert_pushed_times::<SendInvitation>(1);
    assert_eq!(user_audit(id, "created").await, 1);
    assert_eq!(user_audit(id, "invitation_sent").await, 1);
    Ok(())
}

#[laravel::test]
async fn create_validates_name_email_and_uniqueness_ignoring_deleted_users(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let (campus_a, _) = campus_ids().await;
    let create = |body: Value| http_post(&app, "/api/users", &session, body);

    let response = create(json!({ "name": "A", "email": "no-es-correo", "campus_id": campus_a })).await;
    response
        .assert_status(422)
        .assert_json_path("errors.name.0", "El nombre debe tener al menos 2 caracteres.")
        .assert_json_path("errors.email.0", "Ingresa un correo válido.");
    create(json!({ "campus_id": campus_a })).await.assert_status(422);
    create(json!({ "name": "x".repeat(121), "email": "a@example.org", "campus_id": campus_a }))
        .await
        .assert_status(422);
    // Un operador de plantel debe elegir plantel.
    create(json!({ "name": "Sin Plantel", "email": "sp@example.org" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.campus_id.0", "El plantel es obligatorio.");
    // La institución solo la elige un platform_admin.
    create(json!({ "name": "Otra Inst", "email": "oi@example.org", "campus_id": campus_a, "institution_id": 1 }))
        .await
        .assert_status(422);

    create(json!({ "name": "Primera", "email": "dup@example.org", "campus_id": campus_a }))
        .await
        .assert_status(201);
    // Único sin distinguir mayúsculas.
    create(json!({ "name": "Segunda", "email": "DUP@example.org", "campus_id": campus_a }))
        .await
        .assert_status(422)
        .assert_json_path("errors.email.0", "El correo ya está registrado.");
    // Un usuario eliminado libera su correo.
    laravel::db::query!("UPDATE users SET deleted_at = now(), is_active = false WHERE email = 'dup@example.org'")
        .update()
        .await?;
    create(json!({ "name": "Tercera", "email": "dup@example.org", "campus_id": campus_a }))
        .await
        .assert_status(201);
    Ok(())
}

#[laravel::test]
async fn create_checks_the_destination_against_the_actor_scope(app: Application) -> laravel::Result<()> {
    let (_, campus_b) = campus_ids().await;
    let (_, other_campus) = other_institution().await?;
    let (_, op) = actor(&app, "op@example.org", "operator", Some(0)).await;
    // Plantel B (otro plantel) y plantel de otra institución: 404, no 403.
    for campus in [campus_b, other_campus] {
        http_post(
            &app,
            "/api/users",
            &op,
            json!({ "name": "Fuera", "email": "f@example.org", "campus_id": campus }),
        )
        .await
        .assert_status(404);
    }
    // Un super_admin puede crear en cualquier plantel de SU institución y "toda la institución" (null), no en otra.
    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    http_post(
        &app,
        "/api/users",
        &sup,
        json!({ "name": "En B", "email": "b@example.org", "campus_id": campus_b }),
    )
    .await
    .assert_status(201);
    let whole = http_post(
        &app,
        "/api/users",
        &sup,
        json!({ "name": "Toda", "email": "t@example.org", "campus_id": null }),
    )
    .await;
    whole.assert_status(201);
    assert!(whole.json()["user"]["campus"].is_null());
    http_post(
        &app,
        "/api/users",
        &sup,
        json!({ "name": "Otra", "email": "o@example.org", "campus_id": other_campus }),
    )
    .await
    .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn only_a_platform_admin_creates_in_another_institution(app: Application) -> laravel::Result<()> {
    let (institution, campus) = other_institution().await?;
    let (_, platform) = actor(&app, "pa@example.org", "platform_admin", None).await;
    let response = http_post(
        &app,
        "/api/users",
        &platform,
        json!({ "name": "De Otra", "email": "x@example.org", "campus_id": campus, "institution_id": institution }),
    )
    .await;
    response.assert_status(201);
    assert_eq!(response.json()["user"]["institution"]["id"], institution);
    // Un plantel que no pertenece a la institución elegida: 404.
    let (_, campus_a_demo) = (0, campus_ids().await.0);
    http_post(
        &app,
        "/api/users",
        &platform,
        json!({ "name": "Cruzado", "email": "c@example.org", "campus_id": campus_a_demo, "institution_id": institution }),
    )
    .await
    .assert_status(404);
    Ok(())
}

// ---- Regla 5: editar --------------------------------------------------------------------------------------

#[laravel::test]
async fn an_operator_edits_only_the_name_and_cannot_touch_email_or_campus(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &session,
        json!({ "name": "Nombre Nuevo" }),
    )
    .await
    .assert_ok()
    .assert_json_path("user.name", "Nombre Nuevo");
    assert_eq!(user_audit(id, "updated").await, 1);
    // Mandar el mismo correo no es un cambio; uno distinto sí y exige administrator.
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &session,
        json!({ "name": "Otro Nombre", "email": "t@example.org" }),
    )
    .await
    .assert_ok();
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &session,
        json!({ "email": "nuevo@example.org" }),
    )
    .await
    .assert_forbidden()
    .assert_json(json!({ "code": "insufficient_level" }));
    let (_, campus_b) = campus_ids().await;
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &session,
        json!({ "campus_id": campus_b }),
    )
    .await
    .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn changing_email_closes_sessions_and_redirects_a_pending_invitation(app: Application) -> laravel::Result<()> {
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    // Un usuario con sesión viva y una invitación pendiente al correo viejo.
    let id = campus_user("viejo@example.org", "reader", 0).await?;
    let victim = signed_in(&app, "viejo@example.org").await;
    http_get(&app, "/api/me", &victim).await.assert_ok();
    laravel::db::query!("UPDATE users SET invited_at = now() WHERE id = {id}")
        .update()
        .await?;
    laravel::db::query!(
        "INSERT INTO password_reset_tokens (email, token_hash, purpose) VALUES ('viejo@example.org', 'h', 'invitation')"
    )
    .insert()
    .await?;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();

    let queue = queue::fake();
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &admin,
        json!({ "email": "Nuevo@Example.org" }),
    )
    .await
    .assert_ok()
    .assert_json_path("user.email", "nuevo@example.org");
    // Sesiones cerradas, versión incrementada, token anterior invalidado, invitación reenviada.
    http_get(&app, "/api/me", &victim).await.assert_unauthorized();
    let after = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();
    assert_eq!(after, version + 1);
    let tokens = laravel::db::query!("SELECT count(*) FROM password_reset_tokens WHERE email = 'viejo@example.org'")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(tokens, 0);
    queue.assert_pushed_times::<SendInvitation>(1);
    assert_eq!(user_audit(id, "invitation_sent").await, 1);
    // Un correo ya usado: 422.
    campus_user("ocupado@example.org", "reader", 0).await?;
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &admin,
        json!({ "email": "ocupado@example.org" }),
    )
    .await
    .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn changing_campus_closes_sessions_is_audited_as_a_transfer_and_checks_scope(
    app: Application,
) -> laravel::Result<()> {
    let (_, campus_b) = campus_ids().await;
    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    let victim = signed_in(&app, "t@example.org").await;
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &sup,
        json!({ "campus_id": campus_b }),
    )
    .await
    .assert_ok()
    .assert_json_path("user.campus.id", campus_b);
    http_get(&app, "/api/me", &victim).await.assert_unauthorized();
    assert_eq!(user_audit(id, "transferred").await, 1);
    // Un super_admin puede dejarlo en "toda la institución"; un plantel de otra institución es 404.
    http_put(&app, &format!("/api/users/{id}"), &sup, json!({ "campus_id": null }))
        .await
        .assert_ok();
    let (_, foreign) = other_institution().await?;
    http_put(&app, &format!("/api/users/{id}"), &sup, json!({ "campus_id": foreign }))
        .await
        .assert_status(404);
    // Un administrador de plantel no puede dejarlo sin plantel (422) ni moverlo a otro plantel (404).
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let mine = campus_user("m@example.org", "reader", 0).await?;
    http_put(
        &app,
        &format!("/api/users/{mine}"),
        &admin,
        json!({ "campus_id": null }),
    )
    .await
    .assert_status(422);
    http_put(
        &app,
        &format!("/api/users/{mine}"),
        &admin,
        json!({ "campus_id": campus_b }),
    )
    .await
    .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn editing_validates_and_rejects_a_non_json_body(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    http_put(&app, &format!("/api/users/{id}"), &session, json!({ "name": "A" }))
        .await
        .assert_status(422);
    http_put(&app, &format!("/api/users/{id}"), &session, json!({ "name": 5 }))
        .await
        .assert_status(422);
    app.put(format!("/api/users/{id}"))
        .with_cookies_from(&session)
        .header("content-type", "application/json")
        .body("[1]")
        .await
        .assert_status(422);
    Ok(())
}

// ---- Regla 2 / detalle / regla 12 -------------------------------------------------------------------------

#[laravel::test]
async fn out_of_scope_users_are_404_for_every_action_and_higher_level_users_are_403(
    app: Application,
) -> laravel::Result<()> {
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let other_campus = campus_user("b@example.org", "reader", 1).await?;
    let (_, foreign_campus) = other_institution().await?;
    let _ = foreign_campus;
    let foreign = foreign_user("f@example.org", "reader").await?;
    for id in [other_campus, foreign, 987_654_321] {
        http_get(&app, &format!("/api/users/{id}"), &admin)
            .await
            .assert_status(404);
        http_put(&app, &format!("/api/users/{id}"), &admin, json!({ "name": "Cambio" }))
            .await
            .assert_status(404);
        for action in ["deactivate", "reactivate", "invitation", "password-reset"] {
            http_post(&app, &format!("/api/users/{id}/{action}"), &admin, json!({}))
                .await
                .assert_status(404);
        }
        http_delete(&app, &format!("/api/users/{id}/sessions"), &admin)
            .await
            .assert_status(404);
    }
    // Mismo plantel pero con más nivel (otro administrator en settings.users no es mayor; un super_admin sí).
    let boss = campus_user("boss@example.org", "super_admin", 0).await?;
    http_get(&app, &format!("/api/users/{boss}"), &admin)
        .await
        .assert_ok()
        .assert_json_path("user.can.edit_name", false);
    http_put(&app, &format!("/api/users/{boss}"), &admin, json!({ "name": "Cambio" }))
        .await
        .assert_forbidden()
        .assert_json(json!({ "code": "insufficient_level" }));
    for action in ["deactivate", "invitation", "password-reset"] {
        http_post(&app, &format!("/api/users/{boss}/{action}"), &admin, json!({}))
            .await
            .assert_forbidden();
    }
    http_delete(&app, &format!("/api/users/{boss}/sessions"), &admin)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn a_user_with_a_higher_level_in_any_menu_is_protected_too(app: Application) -> laravel::Result<()> {
    // Regla 13: la jerarquía mira el máximo nivel del objetivo en CUALQUIER menú.
    let (_, op) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let target = campus_user("t@example.org", "reader", 0).await?;
    http_put(
        &app,
        &format!("/api/users/{target}"),
        &op,
        json!({ "name": "Cambio Uno" }),
    )
    .await
    .assert_ok();
    app::auth::seed::grant(target, "settings.accesses", "administrator").await?;
    http_put(
        &app,
        &format!("/api/users/{target}"),
        &op,
        json!({ "name": "Cambio Dos" }),
    )
    .await
    .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn the_detail_returns_the_user_row_contract(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "rd@example.org", "reader", Some(0)).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    let response = http_get(&app, &format!("/api/users/{id}"), &session).await;
    response.assert_ok();
    let user = &response.json()["user"];
    for key in [
        "id",
        "name",
        "email",
        "is_active",
        "status",
        "institution",
        "campus",
        "last_login_at",
        "created_at",
        "can",
    ] {
        assert!(user.get(key).is_some(), "falta {key}");
    }
    assert_eq!(user["status"], "active");
    assert_eq!(user["institution"]["short_name"], "Demo");
    assert_eq!(user["campus"]["code"], "A");
    // Un reader no puede nada.
    assert!(user["can"].as_object().unwrap().values().all(|can| *can == false));
    assert_eq!(user["can"].as_object().unwrap().len(), 9);
    Ok(())
}

#[laravel::test]
async fn deleted_users_are_visible_only_to_super_admin(app: Application) -> laravel::Result<()> {
    let id = campus_user("t@example.org", "reader", 0).await?;
    laravel::db::query!("UPDATE users SET deleted_at = now(), is_active = false WHERE id = {id}")
        .update()
        .await?;
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    http_get(&app, &format!("/api/users/{id}"), &admin)
        .await
        .assert_status(404);
    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    http_get(&app, &format!("/api/users/{id}"), &sup)
        .await
        .assert_ok()
        .assert_json_path("user.status", "deleted")
        .assert_json_path("user.can.restore", true);
    Ok(())
}

// ---- Opciones para los selects ----------------------------------------------------------------------------

#[laravel::test]
async fn campus_options_follow_the_scope_and_the_institution_selector_is_platform_only(
    app: Application,
) -> laravel::Result<()> {
    let (a, b) = campus_ids().await;
    let (institution, foreign) = other_institution().await?;
    let (_, op) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let ids = |response: &TestResponse| -> Vec<i64> {
        response
            .json()
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_i64().unwrap())
            .collect()
    };
    let response = http_get(&app, "/api/campuses/options", &op).await;
    response.assert_ok();
    assert_eq!(ids(&response), vec![a]);
    assert!(response.json()[0]["code"].is_string() && response.json()[0]["name"].is_string());
    http_get(
        &app,
        &format!("/api/campuses/options?institution_id={institution}"),
        &op,
    )
    .await
    .assert_status(422);

    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let response = http_get(&app, "/api/campuses/options", &sup).await;
    let all = ids(&response);
    assert!(all.contains(&a) && all.contains(&b) && !all.contains(&foreign));

    let (_, platform) = actor(&app, "pa@example.org", "platform_admin", None).await;
    let response = http_get(
        &app,
        &format!("/api/campuses/options?institution_id={institution}"),
        &platform,
    )
    .await;
    assert_eq!(ids(&response), vec![foreign]);
    http_get(&app, "/api/campuses/options?institution_id=999999", &platform)
        .await
        .assert_status(404);
    http_get(&app, "/api/campuses/options?institution_id=abc", &platform)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn institution_options_are_only_for_platform_admins(app: Application) -> laravel::Result<()> {
    other_institution().await?;
    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    http_get(&app, "/api/institutions/options", &sup)
        .await
        .assert_forbidden();
    let (_, platform) = actor(&app, "pa@example.org", "platform_admin", None).await;
    let response = http_get(&app, "/api/institutions/options", &platform).await;
    response.assert_ok();
    let body = response.json();
    let names: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["short_name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Demo") && names.contains(&"Otra"));
    assert!(response.json()[0]["id"].is_i64() && response.json()[0]["name"].is_string());
    Ok(())
}
