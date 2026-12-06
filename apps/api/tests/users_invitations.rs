//! Invitaciones (docs/users/03 reglas 4, 5, 7 y 9): el job con Mailpit (transporte falso en pruebas), el enlace,
//! la aceptación pública (un solo uso, 72 h, genérica, política de contraseña, límite por IP) y su aislamiento del
//! flujo de reset.
mod common;

use app::jobs::{SendInvitation, SendPasswordReset};
use app::mail::{InvitationMail, ResetPasswordMail};
use common::*;
use laravel::testing::prelude::*;
use laravel::{mail, queue};
use serde_json::Value;

const NEW_PASSWORD: &str = "Nueva-clave-2026";

/// Crea (por HTTP) un usuario invitado en el plantel A y devuelve su id.
async fn invite(app: &Application, creator: &laravel::testing::TestResponse, email: &str) -> i64 {
    let _queue = queue::fake();
    let (campus_a, _) = campus_ids().await;
    let response = http_post(
        app,
        "/api/users",
        creator,
        json!({ "name": "Invitada", "email": email, "campus_id": campus_a }),
    )
    .await;
    response.assert_status(201);
    response.json()["user"]["id"].as_i64().unwrap()
}

/// Ejecuta el job y devuelve `(token, url)` del correo de invitación (sin enviarlo de verdad).
async fn invitation_link(app: &Application, user_id: i64) -> Option<(String, String)> {
    let mail = mail::fake();
    app.job(SendInvitation { user_id }).await.assert_succeeded();
    let url = mail.sent::<InvitationMail>().first()?.mailable().url.clone();
    let token = url.split("token=").nth(1)?.split('&').next()?.to_owned();
    Some((token, url))
}

fn accept_body(token: &str, email: &str, password: &str) -> Value {
    json!({ "token": token, "email": email, "password": password, "password_confirmation": password })
}

async fn accept(app: &Application, ip: [u8; 4], body: Value) -> laravel::testing::TestResponse {
    app.post("/api/auth/accept-invitation").with_ip(ip).json(body).await
}

#[laravel::test]
async fn the_job_sends_the_link_to_the_frontend_and_stores_only_the_hash(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, url) = invitation_link(&app, id).await.expect("correo de invitación");
    assert!(
        url.starts_with("http://localhost:8100/accept-invitation?token="),
        "{url}"
    );
    assert!(url.ends_with("&email=nueva%40example.org"), "{url}");
    let row =
        laravel::db::query!("SELECT token_hash, purpose FROM password_reset_tokens WHERE email = 'nueva@example.org'")
            .select_one()
            .await?
            .unwrap();
    assert_ne!(row.try_get::<String>("token_hash")?, token);
    assert_eq!(row.try_get::<String>("purpose")?, "invitation");
    // Un reenvío reemplaza al token anterior: el viejo deja de servir.
    let (second, _) = invitation_link(&app, id).await.unwrap();
    assert_ne!(token, second);
    accept(
        &app,
        [198, 51, 1, 1],
        accept_body(&token, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_status(422);
    accept(
        &app,
        [198, 51, 1, 1],
        accept_body(&second, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_ok();
    Ok(())
}

#[laravel::test]
async fn the_job_sends_nothing_when_the_invitation_no_longer_applies(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    // Inactiva, eliminada o ya aceptada: ni correo ni token.
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {id}")
        .update()
        .await?;
    assert!(invitation_link(&app, id).await.is_none());
    laravel::db::query!("UPDATE users SET is_active = true, deleted_at = now() WHERE id = {id}")
        .update()
        .await?;
    assert!(invitation_link(&app, id).await.is_none());
    laravel::db::query!("UPDATE users SET deleted_at = NULL, invitation_accepted_at = now() WHERE id = {id}")
        .update()
        .await?;
    assert!(invitation_link(&app, id).await.is_none());
    let tokens = laravel::db::query!("SELECT count(*) FROM password_reset_tokens")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(tokens, 0);
    Ok(())
}

#[laravel::test]
async fn full_flow_create_accept_sign_in_once_only(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    // Mientras no acepta: no puede entrar (mismo 422 genérico que una contraseña mala) y figura como invitada.
    let blocked = login(&app, "nueva@example.org", PASSWORD).await;
    blocked
        .assert_status(422)
        .assert_json(json!({ "message": "Credenciales inválidas" }));
    let wrong = login(&app, "op@example.org", "otra-cosa-1234").await;
    assert_eq!(blocked.text(), wrong.text());
    http_get(&app, &format!("/api/users/{id}"), &session)
        .await
        .assert_json_path("user.status", "invited");

    let (token, _) = invitation_link(&app, id).await.unwrap();
    accept(
        &app,
        [198, 51, 2, 1],
        accept_body(&token, "NUEVA@example.org", NEW_PASSWORD),
    )
    .await
    .assert_ok()
    .assert_json(json!({ "message": "Tu contraseña quedó definida. Inicia sesión." }));
    login(&app, "nueva@example.org", NEW_PASSWORD).await.assert_ok();
    http_get(&app, &format!("/api/users/{id}"), &session)
        .await
        .assert_json_path("user.status", "active");
    let accepted = laravel::db::query!("SELECT invitation_accepted_at IS NOT NULL FROM users WHERE id = {id}")
        .scalar::<bool>()
        .await?
        .unwrap();
    assert!(accepted);
    let left = laravel::db::query!("SELECT count(*) FROM password_reset_tokens WHERE email = 'nueva@example.org'")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!(user_audit(id, "invitation_accepted").await, 1);
    // Un solo uso: el mismo cuerpo vuelve a fallar con el mensaje genérico.
    accept(
        &app,
        [198, 51, 2, 1],
        accept_body(&token, "nueva@example.org", "Otra-clave-2026"),
    )
    .await
    .assert_status(422)
    .assert_json(json!({ "message": "Enlace inválido o vencido" }));
    Ok(())
}

#[laravel::test]
async fn the_invitation_expires_after_72_hours(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, _) = invitation_link(&app, id).await.unwrap();
    app.travel(73.hours());
    accept(
        &app,
        [198, 51, 3, 1],
        accept_body(&token, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_status(422)
    .assert_json(json!({ "message": "Enlace inválido o vencido" }));
    Ok(())
}

#[laravel::test]
async fn the_invitation_is_still_valid_inside_the_72_hours(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, _) = invitation_link(&app, id).await.unwrap();
    app.travel(71.hours());
    accept(
        &app,
        [198, 51, 4, 1],
        accept_body(&token, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_ok();
    Ok(())
}

#[laravel::test]
async fn every_failed_branch_answers_the_same_generic_422(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, _) = invitation_link(&app, id).await.unwrap();
    let off = invite(&app, &session, "off@example.org").await;
    let (off_token, _) = invitation_link(&app, off).await.unwrap();
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {off}")
        .update()
        .await?;
    let gone = invite(&app, &session, "gone@example.org").await;
    let (gone_token, _) = invitation_link(&app, gone).await.unwrap();
    laravel::db::query!("UPDATE users SET deleted_at = now(), is_active = false WHERE id = {gone}")
        .update()
        .await?;

    let mut texts = Vec::new();
    for (token, email) in [
        ("falso", "nueva@example.org"),
        (token.as_str(), "nadie@example.org"),
        ("falso", "nadie@example.org"),
        (off_token.as_str(), "off@example.org"),
        (gone_token.as_str(), "gone@example.org"),
    ] {
        let response = accept(&app, [198, 51, 5, 1], accept_body(token, email, NEW_PASSWORD)).await;
        response.assert_status(422);
        texts.push(response.text());
    }
    assert!(texts.windows(2).all(|pair| pair[0] == pair[1]), "{texts:?}");
    assert!(texts[0].contains("Enlace inválido o vencido"));
    Ok(())
}

#[laravel::test]
async fn the_password_policy_and_confirmation_apply_and_do_not_burn_the_token(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, _) = invitation_link(&app, id).await.unwrap();
    let weak = accept(&app, [198, 51, 6, 1], accept_body(&token, "nueva@example.org", "corta")).await;
    weak.assert_status(422);
    assert!(weak.json()["errors"]["password"][0].is_string());
    accept(&app, [198, 51, 6, 1], json!({ "token": token, "email": "nueva@example.org", "password": NEW_PASSWORD, "password_confirmation": "distinta-clave-1" }))
        .await
        .assert_status(422);
    accept(
        &app,
        [198, 51, 6, 1],
        accept_body(&token, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_ok();
    Ok(())
}

#[laravel::test]
async fn the_accept_endpoint_has_its_own_rate_limit_per_ip(app: Application) -> laravel::Result<()> {
    let ip = [198, 51, 7, 1];
    let mut limited = false;
    for _ in 0..14 {
        let response = accept(&app, ip, accept_body("falso", "nadie@example.org", NEW_PASSWORD)).await;
        if response.status().as_u16() == 429 {
            assert!(response.header("retry-after").is_some());
            limited = true;
            break;
        }
    }
    assert!(limited, "más de 10 intentos por minuto deben dar 429");
    // Otra IP no se ve afectada.
    accept(
        &app,
        [198, 51, 7, 2],
        accept_body("falso", "nadie@example.org", NEW_PASSWORD),
    )
    .await
    .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn invitation_and_reset_tokens_do_not_work_in_the_other_flow(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, _) = invitation_link(&app, id).await.unwrap();
    // El token de invitación no sirve en el reset.
    app.post("/api/auth/reset-password")
        .json(accept_body(&token, "nueva@example.org", NEW_PASSWORD))
        .await
        .assert_status(422);
    accept(
        &app,
        [198, 51, 8, 1],
        accept_body(&token, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_ok();

    // Un token de reset no sirve para aceptar una invitación.
    let other = invite(&app, &session, "otra@example.org").await;
    let mail = mail::fake();
    laravel::db::query!("UPDATE users SET invitation_accepted_at = now(), password = (SELECT password FROM users WHERE id = {id}) WHERE id = {other}")
        .update()
        .await?;
    app.job(SendPasswordReset {
        email: "otra@example.org".into(),
    })
    .await
    .assert_succeeded();
    let url = mail.sent::<ResetPasswordMail>()[0].mailable().url.clone();
    let reset = url
        .split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_owned();
    laravel::db::query!("UPDATE users SET invitation_accepted_at = NULL WHERE id = {other}")
        .update()
        .await?;
    accept(
        &app,
        [198, 51, 8, 2],
        accept_body(&reset, "otra@example.org", NEW_PASSWORD),
    )
    .await
    .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn forgot_password_cannot_skip_or_invalidate_a_pending_invitation(app: Application) -> laravel::Result<()> {
    let (_, session) = actor(&app, "op@example.org", "operator", Some(0)).await;
    let id = invite(&app, &session, "nueva@example.org").await;
    let (token, _) = invitation_link(&app, id).await.unwrap();
    let mail = mail::fake();
    app.job(SendPasswordReset {
        email: "nueva@example.org".into(),
    })
    .await
    .assert_succeeded();
    assert!(mail.sent::<ResetPasswordMail>().is_empty());
    accept(
        &app,
        [198, 51, 9, 1],
        accept_body(&token, "nueva@example.org", NEW_PASSWORD),
    )
    .await
    .assert_ok();
    Ok(())
}

#[laravel::test]
async fn the_invitation_mail_renders_with_an_unescaped_text_link(_app: Application) -> laravel::Result<()> {
    let email = mail::render(InvitationMail {
        url: "http://localhost:8100/accept-invitation?token=abc&email=a%40b.org".into(),
        hours: 72,
    })?;
    assert!(email.text().unwrap().contains("token=abc&email=a%40b.org"));
    assert!(email.text().unwrap().contains("72 horas"));
    assert!(email.html().unwrap().contains("Crear mi contraseña"));
    Ok(())
}
