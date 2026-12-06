//! Acciones sobre un usuario existente (docs/users/03 reglas 1, 3, 6, 7, 8, 11): matriz de acceso por acción y
//! nivel, auto-daño, último platform_admin, desactivar/reactivar, invitación, restablecimiento, cierre de
//! sesiones, eliminar/restaurar y auditoría por acción.
mod common;

use app::auth::seed::{grant, grant_all};
use app::jobs::{SendInvitation, SendPasswordReset};
use common::*;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;

/// Una acción de la matriz: verbo, sufijo de la ruta, nivel mínimo (índice en `LEVEL_NAMES`) y estado esperado
/// al pasar (contra un lector activo, con la invitación ya aceptada, del plantel A).
struct Action {
    name: &'static str,
    method: &'static str,
    suffix: &'static str,
    min: usize,
    body: fn() -> Value,
    ok: u16,
}

const ACTIONS: &[Action] = &[
    Action {
        name: "edit name",
        method: "PUT",
        suffix: "",
        min: 1,
        body: || json!({ "name": "Nombre Nuevo" }),
        ok: 200,
    },
    Action {
        name: "deactivate",
        method: "POST",
        suffix: "/deactivate",
        min: 2,
        body: || json!({}),
        ok: 200,
    },
    Action {
        name: "reactivate",
        method: "POST",
        suffix: "/reactivate",
        min: 2,
        body: || json!({}),
        ok: 200,
    },
    // La invitación ya se aceptó (usuario normal): no hay nada que reenviar.
    Action {
        name: "resend invitation",
        method: "POST",
        suffix: "/invitation",
        min: 2,
        body: || json!({}),
        ok: 409,
    },
    Action {
        name: "password reset",
        method: "POST",
        suffix: "/password-reset",
        min: 2,
        body: || json!({}),
        ok: 204,
    },
    Action {
        name: "revoke sessions",
        method: "DELETE",
        suffix: "/sessions",
        min: 2,
        body: || json!({}),
        ok: 204,
    },
    Action {
        name: "delete",
        method: "DELETE",
        suffix: "",
        min: 3,
        body: || json!({}),
        ok: 204,
    },
    // El objetivo está vivo: restaurar no encuentra ningún eliminado.
    Action {
        name: "restore",
        method: "POST",
        suffix: "/restore",
        min: 3,
        body: || json!({}),
        ok: 404,
    },
];

#[laravel::test]
async fn access_matrix_every_action_by_every_level(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    for (a, action) in ACTIONS.iter().enumerate() {
        for (l, level) in LEVEL_NAMES.iter().enumerate() {
            // Actor del plantel A (el de platform_admin y super_admin, sin plantel) y un objetivo nuevo del A.
            let campus = (l < 3).then_some(0);
            let (_, session) = actor(&app, &format!("act{a}l{l}@example.org"), level, campus).await;
            let target = campus_user(&format!("t{a}l{l}@example.org"), "reader", 0).await?;
            let uri = format!("/api/users/{target}{}", action.suffix);
            let body = (action.body)();
            let response = match action.method {
                "PUT" => http_put(&app, &uri, &session, body).await,
                "POST" => http_post(&app, &uri, &session, body).await,
                _ => http_delete(&app, &uri, &session).await,
            };
            let expected = if l >= action.min { action.ok } else { 403 };
            assert_eq!(
                response.status().as_u16(),
                expected,
                "{} con {level}: {}",
                action.name,
                response.text()
            );
        }
    }
    Ok(())
}

// ---- Regla 3: sin auto-daño; último platform_admin ----------------------------------------------------------

#[laravel::test]
async fn nobody_deactivates_deletes_or_closes_their_own_sessions_from_here(app: Application) -> laravel::Result<()> {
    let (me, session) = actor(&app, "sup@example.org", "super_admin", None).await;
    for (method, uri) in [
        ("POST", format!("/api/users/{me}/deactivate")),
        ("DELETE", format!("/api/users/{me}")),
        ("DELETE", format!("/api/users/{me}/sessions")),
    ] {
        let response = if method == "POST" {
            http_post(&app, &uri, &session, json!({})).await
        } else {
            http_delete(&app, &uri, &session).await
        };
        response
            .assert_forbidden()
            .assert_json(json!({ "code": "self_action" }));
    }
    // Su propio nombre sí; su propio correo (cerraría su sesión) no.
    http_put(
        &app,
        &format!("/api/users/{me}"),
        &session,
        json!({ "name": "Mi Nombre" }),
    )
    .await
    .assert_ok();
    http_put(
        &app,
        &format!("/api/users/{me}"),
        &session,
        json!({ "email": "otro@example.org" }),
    )
    .await
    .assert_forbidden();
    http_get(&app, &format!("/api/users/{me}"), &session)
        .await
        .assert_json_path("user.can.deactivate", false)
        .assert_json_path("user.can.delete", false)
        .assert_json_path("user.can.revoke_sessions", false);
    Ok(())
}

#[laravel::test]
async fn the_last_effective_platform_admin_is_protected_with_409(app: Application) -> laravel::Result<()> {
    // El actor opera como platform_admin en `settings.users` pero NO es administración efectiva.
    let (_, session) = actor(&app, "op@example.org", "platform_admin", None).await;
    let first = bare("p1@example.org", None).await?;
    grant_all(first, "platform_admin").await?;
    let second = bare("p2@example.org", None).await?;
    grant_all(second, "platform_admin").await?;

    http_post(&app, &format!("/api/users/{first}/deactivate"), &session, json!({}))
        .await
        .assert_ok();
    http_post(&app, &format!("/api/users/{second}/deactivate"), &session, json!({}))
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "last_platform_admin" }));
    http_delete(&app, &format!("/api/users/{second}"), &session)
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "last_platform_admin" }));
    // Con el primero reactivado ya sobra uno.
    http_post(&app, &format!("/api/users/{first}/reactivate"), &session, json!({}))
        .await
        .assert_ok();
    http_post(&app, &format!("/api/users/{second}/deactivate"), &session, json!({}))
        .await
        .assert_ok();
    Ok(())
}

// ---- Regla 6: desactivar / reactivar ------------------------------------------------------------------------

#[laravel::test]
async fn deactivating_closes_sessions_blocks_login_and_reactivating_does_not_restore_them(
    app: Application,
) -> laravel::Result<()> {
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    let victim = signed_in(&app, "t@example.org").await;
    http_get(&app, "/api/me", &victim).await.assert_ok();

    http_post(&app, &format!("/api/users/{id}/deactivate"), &admin, json!({}))
        .await
        .assert_ok()
        .assert_json_path("user.status", "inactive")
        .assert_json_path("user.is_active", false)
        .assert_json_path("user.can.reactivate", true)
        .assert_json_path("user.can.deactivate", false);
    http_get(&app, "/api/me", &victim).await.assert_unauthorized();
    login(&app, "t@example.org", PASSWORD).await.assert_status(422);

    http_post(&app, &format!("/api/users/{id}/reactivate"), &admin, json!({}))
        .await
        .assert_ok()
        .assert_json_path("user.status", "active");
    http_get(&app, "/api/me", &victim).await.assert_unauthorized();
    login(&app, "t@example.org", PASSWORD).await.assert_ok();
    assert_eq!(
        (user_audit(id, "deactivated").await, user_audit(id, "reactivated").await),
        (1, 1)
    );
    Ok(())
}

// ---- Regla 7: invitación, restablecimiento, sesiones ---------------------------------------------------------

#[laravel::test]
async fn resending_the_invitation_needs_a_pending_active_user_and_invalidates_the_previous_token(
    app: Application,
) -> laravel::Result<()> {
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let pending = campus_user("p@example.org", "reader", 0).await?;
    laravel::db::query!("UPDATE users SET password = NULL, invited_at = now() WHERE id = {pending}")
        .update()
        .await?;
    laravel::db::query!(
        "INSERT INTO password_reset_tokens (email, token_hash, purpose) VALUES ('p@example.org', 'viejo', 'invitation')"
    )
    .insert()
    .await?;
    let queue = queue::fake();
    http_post(&app, &format!("/api/users/{pending}/invitation"), &admin, json!({}))
        .await
        .assert_no_content();
    queue.assert_pushed_times::<SendInvitation>(1);
    let left = laravel::db::query!("SELECT count(*) FROM password_reset_tokens WHERE email = 'p@example.org'")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(left, 0, "el token previo ya no sirve");
    assert_eq!(user_audit(pending, "invitation_sent").await, 1);

    // Inactivo con invitación pendiente: no se reenvía. Aceptada: tampoco.
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {pending}")
        .update()
        .await?;
    http_post(&app, &format!("/api/users/{pending}/invitation"), &admin, json!({}))
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "invitation_not_pending" }));
    let accepted = campus_user("a@example.org", "reader", 0).await?;
    http_post(&app, &format!("/api/users/{accepted}/invitation"), &admin, json!({}))
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "invitation_not_pending" }));
    Ok(())
}

#[laravel::test]
async fn the_password_reset_reuses_the_reset_flow_only_after_the_invitation_was_accepted(
    app: Application,
) -> laravel::Result<()> {
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let queue = queue::fake();
    let accepted = campus_user("a@example.org", "reader", 0).await?;
    http_post(
        &app,
        &format!("/api/users/{accepted}/password-reset"),
        &admin,
        json!({}),
    )
    .await
    .assert_no_content();
    queue.assert_pushed_times::<SendPasswordReset>(1);
    assert_eq!(user_audit(accepted, "password_reset_sent").await, 1);

    let pending = campus_user("p@example.org", "reader", 0).await?;
    laravel::db::query!("UPDATE users SET password = NULL, invited_at = now() WHERE id = {pending}")
        .update()
        .await?;
    http_post(&app, &format!("/api/users/{pending}/password-reset"), &admin, json!({}))
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "invitation_pending" }));
    queue.assert_pushed_times::<SendPasswordReset>(1);
    Ok(())
}

#[laravel::test]
async fn closing_sessions_deletes_them_bumps_the_version_and_audits_the_count(app: Application) -> laravel::Result<()> {
    let (_, admin) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    let first = signed_in(&app, "t@example.org").await;
    let second = signed_in(&app, "t@example.org").await;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();
    http_delete(&app, &format!("/api/users/{id}/sessions"), &admin)
        .await
        .assert_no_content();
    for session in [&first, &second] {
        http_get(&app, "/api/me", session).await.assert_unauthorized();
    }
    let after = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();
    assert_eq!(after, version + 1);
    let remaining = laravel::db::query!("SELECT count(*) FROM sessions WHERE user_id = {id}")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(remaining, 0);
    let meta = laravel::db::query!(
        "SELECT meta->>'count' FROM audit_logs WHERE entity_id = {id} AND action = 'sessions_revoked'"
    )
    .scalar::<String>()
    .await?
    .unwrap();
    assert_eq!(meta, "2");
    // El usuario puede volver a entrar.
    login(&app, "t@example.org", PASSWORD).await.assert_ok();
    Ok(())
}

// ---- Regla 8: eliminar / restaurar ---------------------------------------------------------------------------

#[laravel::test]
async fn delete_is_soft_hides_the_user_and_restore_leaves_it_inactive(app: Application) -> laravel::Result<()> {
    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    let victim = signed_in(&app, "t@example.org").await;

    http_delete(&app, &format!("/api/users/{id}"), &sup)
        .await
        .assert_no_content();
    http_get(&app, "/api/me", &victim).await.assert_unauthorized();
    login(&app, "t@example.org", PASSWORD).await.assert_status(422);
    let row = laravel::db::query!("SELECT deleted_at IS NOT NULL AS deleted, is_active FROM users WHERE id = {id}")
        .select_one()
        .await?
        .unwrap();
    assert!(
        row.try_get::<bool>("deleted")? && !row.try_get::<bool>("is_active")?,
        "soft delete: la fila sigue y está desactivada"
    );
    let visible = http_get(&app, "/api/users?per_page=50", &sup).await;
    assert!(!visible.json()["data"].as_array().unwrap().iter().any(|r| r["id"] == id));
    // Eliminarlo otra vez ya no lo encuentra.
    http_delete(&app, &format!("/api/users/{id}"), &sup)
        .await
        .assert_status(404);

    http_post(&app, &format!("/api/users/{id}/restore"), &sup, json!({}))
        .await
        .assert_ok()
        .assert_json_path("user.status", "inactive")
        .assert_json_path("user.can.reactivate", true);
    login(&app, "t@example.org", PASSWORD).await.assert_status(422);
    assert_eq!(
        (user_audit(id, "deleted").await, user_audit(id, "restored").await),
        (1, 1)
    );
    Ok(())
}

#[laravel::test]
async fn restore_conflicts_when_the_email_was_taken_meanwhile_and_respects_scope(
    app: Application,
) -> laravel::Result<()> {
    let (_, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let id = campus_user("t@example.org", "reader", 0).await?;
    http_delete(&app, &format!("/api/users/{id}"), &sup)
        .await
        .assert_no_content();
    campus_user("t@example.org", "reader", 1).await?; // el correo quedó libre y lo tomó otra persona
    http_post(&app, &format!("/api/users/{id}/restore"), &sup, json!({}))
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "email_taken" }));
    // Un eliminado de otra institución no existe para un super_admin.
    let foreign = foreign_user("f@example.org", "reader").await?;
    laravel::db::query!("UPDATE users SET deleted_at = now(), is_active = false WHERE id = {foreign}")
        .update()
        .await?;
    http_post(&app, &format!("/api/users/{foreign}/restore"), &sup, json!({}))
        .await
        .assert_status(404);
    // Ni un eliminado con más nivel que el actor (jerarquía).
    let (_, op_sup) = actor(&app, "s2@example.org", "super_admin", None).await;
    let top = campus_user("top@example.org", "platform_admin", 0).await?;
    laravel::db::query!("UPDATE users SET deleted_at = now(), is_active = false WHERE id = {top}")
        .update()
        .await?;
    http_post(&app, &format!("/api/users/{top}/restore"), &op_sup, json!({}))
        .await
        .assert_forbidden();
    Ok(())
}

// ---- Regla 11: auditoría -------------------------------------------------------------------------------------

#[laravel::test]
async fn every_action_audits_once_with_only_whitelisted_fields_and_no_secrets(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (actor_id, sup) = actor(&app, "sup@example.org", "super_admin", None).await;
    let (_, campus_b) = campus_ids().await;
    let created = http_post(
        &app,
        "/api/users",
        &sup,
        json!({ "name": "Auditada", "email": "au@example.org", "campus_id": campus_ids().await.0 }),
    )
    .await;
    let id = created.json()["user"]["id"].as_i64().unwrap();
    http_put(
        &app,
        &format!("/api/users/{id}"),
        &sup,
        json!({ "name": "Auditada Dos", "email": "au2@example.org", "campus_id": campus_b }),
    )
    .await
    .assert_ok();
    // Reenviar la invitación solo aplica mientras siga pendiente; queda pendiente porque nadie la aceptó.
    http_post(&app, &format!("/api/users/{id}/invitation"), &sup, json!({}))
        .await
        .assert_no_content();
    http_delete(&app, &format!("/api/users/{id}/sessions"), &sup)
        .await
        .assert_no_content();
    http_post(&app, &format!("/api/users/{id}/deactivate"), &sup, json!({}))
        .await
        .assert_ok();
    http_post(&app, &format!("/api/users/{id}/reactivate"), &sup, json!({}))
        .await
        .assert_ok();
    http_delete(&app, &format!("/api/users/{id}"), &sup)
        .await
        .assert_no_content();
    http_post(&app, &format!("/api/users/{id}/restore"), &sup, json!({}))
        .await
        .assert_ok();
    let other = campus_user("ya@example.org", "reader", 0).await?;
    http_post(&app, &format!("/api/users/{other}/password-reset"), &sup, json!({}))
        .await
        .assert_no_content();

    let actions = laravel::db::query!(
        "SELECT action FROM audit_logs WHERE entity_type = 'user' AND entity_id = {id} ORDER BY id"
    )
    .select_as::<String>()
    .await?;
    assert_eq!(
        actions,
        [
            "created",
            "invitation_sent",
            "updated",
            "transferred",
            // al cambiar el correo con la invitación pendiente se reenvía al correo nuevo
            "invitation_sent",
            "invitation_sent",
            "sessions_revoked",
            "deactivated",
            "reactivated",
            "deleted",
            "restored",
        ]
    );
    assert_eq!(user_audit(other, "password_reset_sent").await, 1);
    // Todas las filas guardan al actor, el alcance vigente y nada de secretos.
    let logs = laravel::db::query!("SELECT changes::text || meta::text FROM audit_logs WHERE entity_type = 'user'")
        .select_as::<String>()
        .await?;
    for text in logs {
        for secret in ["password", "token", "hash", "secret"] {
            assert!(!text.contains(secret), "{secret} en {text}");
        }
    }
    let by_actor =
        laravel::db::query!("SELECT count(*) FROM audit_logs WHERE entity_id = {id} AND actor_user_id = {actor_id}")
            .scalar::<i64>()
            .await?
            .unwrap();
    assert_eq!(by_actor, 11);
    // El historial de la pantalla los devuelve.
    http_get(&app, &format!("/api/audit/user/{id}"), &sup).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn a_high_level_in_another_menu_does_not_raise_the_level_in_settings_users(
    app: Application,
) -> laravel::Result<()> {
    // Control: conceder platform_admin en otros menús no cambia lo que `settings.users` permite.
    let (id, session) = actor(&app, "adm@example.org", "administrator", Some(0)).await;
    grant(id, "settings.accesses", "platform_admin").await?;
    let target = campus_user("t@example.org", "reader", 0).await?;
    http_delete(&app, &format!("/api/users/{target}"), &session)
        .await
        .assert_forbidden();
    Ok(())
}
