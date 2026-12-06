mod common;

use app::jobs::SendPasswordReset;
use app::mail::ResetPasswordMail;
use common::*;
use laravel::testing::prelude::*;
use laravel::{mail, queue};

async fn reset_link(app: &Application, email: &str) -> Option<(String, String)> {
    let mail = mail::fake();
    app.job(SendPasswordReset {
        email: email.to_owned(),
    })
    .await
    .assert_succeeded();
    let sent = mail.sent::<ResetPasswordMail>();
    let url = sent.first()?.mailable().url.clone();
    let query = url
        .split_once("/reset-password?")
        .expect("enlace al front")
        .1
        .to_owned();
    assert!(url.starts_with("http://localhost:8100/reset-password?token="), "{url}");
    let token = query.split('&').next()?.trim_start_matches("token=").to_owned();
    Some((token, url))
}

// Reglas 18–20.

#[laravel::test]
async fn forgot_password_answers_identically_and_queues_a_job_for_everyone(app: Application) -> laravel::Result<()> {
    user("ok@example.org", "reader").await?;
    let off = user("off@example.org", "reader").await?;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {off}")
        .update()
        .await?;
    let queue = queue::fake();
    let mut bodies = Vec::new();
    for email in ["ok@example.org", "off@example.org", "nadie@example.org"] {
        let response = app
            .post("/api/auth/forgot-password")
            .json(json!({ "email": email }))
            .await;
        response.assert_ok();
        bodies.push(response.text());
    }
    assert!(bodies.windows(2).all(|pair| pair[0] == pair[1]), "{bodies:?}");
    queue.assert_pushed_times::<SendPasswordReset>(3);
    Ok(())
}

#[laravel::test]
async fn only_active_users_get_a_link_and_it_points_to_the_frontend(app: Application) -> laravel::Result<()> {
    user("ok@example.org", "reader").await?;
    let off = user("off@example.org", "reader").await?;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {off}")
        .update()
        .await?;

    assert!(reset_link(&app, "off@example.org").await.is_none());
    assert!(reset_link(&app, "nadie@example.org").await.is_none());
    let (token, url) = reset_link(&app, "ok@example.org").await.expect("enlace");
    assert!(url.contains("email=ok%40example.org"), "{url}");
    // En la base solo queda el hash del token.
    let stored = laravel::db::query!("SELECT token_hash FROM password_reset_tokens WHERE email = 'ok@example.org'")
        .scalar::<String>()
        .await?
        .unwrap();
    assert_ne!(stored, token);
    Ok(())
}

#[laravel::test]
async fn reset_changes_the_password_once_and_revokes_sessions(app: Application) -> laravel::Result<()> {
    let id = user("ok@example.org", "reader").await?;
    let old = signed_in(&app, "ok@example.org").await;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();
    let (token, _) = reset_link(&app, "ok@example.org").await.unwrap();
    let new_password = "Nueva-clave-2026";

    app.post("/api/auth/reset-password")
        .json(json!({ "token": token, "email": "OK@example.org", "password": new_password, "password_confirmation": new_password }))
        .await
        .assert_ok();
    assert_eq!(
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await?,
        Some(version + 1)
    );
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) FROM sessions WHERE user_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    app.get("/api/me").with_cookies_from(&old).await.assert_unauthorized();
    login(&app, "ok@example.org", PASSWORD).await.assert_status(422);
    login(&app, "ok@example.org", new_password).await.assert_ok();

    // Un solo uso: repetir el mismo token falla con el mismo cuerpo genérico.
    let again = app
        .post("/api/auth/reset-password")
        .json(json!({ "token": token, "email": "ok@example.org", "password": new_password, "password_confirmation": new_password }))
        .await;
    again
        .assert_status(422)
        .assert_json(json!({ "message": "Enlace inválido o vencido" }));
    Ok(())
}

#[laravel::test]
async fn invalid_user_invalid_token_and_expired_token_share_one_generic_422(app: Application) -> laravel::Result<()> {
    user("ok@example.org", "reader").await?;
    let (token, _) = reset_link(&app, "ok@example.org").await.unwrap();
    let body = |token: &str, email: &str| json!({ "token": token, "email": email, "password": "Nueva-clave-2026", "password_confirmation": "Nueva-clave-2026" });

    let mut texts = Vec::new();
    for (t, e) in [
        ("falso", "ok@example.org"),
        (token.as_str(), "nadie@example.org"),
        ("falso", "nadie@example.org"),
    ] {
        let response = app.post("/api/auth/reset-password").json(body(t, e)).await;
        response.assert_status(422);
        texts.push(response.text());
    }
    // Vencido (60 min).
    app.travel(61.minutes());
    let expired = app
        .post("/api/auth/reset-password")
        .json(body(&token, "ok@example.org"))
        .await;
    expired.assert_status(422);
    texts.push(expired.text());
    assert!(texts.windows(2).all(|pair| pair[0] == pair[1]), "{texts:?}");
    assert!(texts[0].contains("Enlace inválido o vencido"));
    Ok(())
}

#[laravel::test]
async fn two_concurrent_resets_only_one_wins(app: Application) -> laravel::Result<()> {
    user("ok@example.org", "reader").await?;
    let (token, _) = reset_link(&app, "ok@example.org").await.unwrap();
    let request = |password: &'static str| {
        let (app, token) = (&app, token.clone());
        async move {
            app.post("/api/auth/reset-password")
                .json(json!({ "token": token, "email": "ok@example.org", "password": password, "password_confirmation": password }))
                .await
                .status()
                .as_u16()
        }
    };
    let (a, b) = tokio::join!(request("Primera-clave-2026"), request("Segunda-clave-2026"));
    let mut statuses = [a, b];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 422]);
    Ok(())
}

#[laravel::test]
async fn reset_invalidates_a_pending_two_factor_challenge(app: Application) -> laravel::Result<()> {
    user("ok@example.org", "reader").await?;
    enroll_two_factor(&app, "ok@example.org").await;
    let pending = login(&app, "ok@example.org", PASSWORD).await;
    pending.assert_ok().assert_json(json!({ "two_factor_required": true }));
    let (token, _) = reset_link(&app, "ok@example.org").await.unwrap();
    app.post("/api/auth/reset-password")
        .json(json!({ "token": token, "email": "ok@example.org", "password": "Nueva-clave-2026", "password_confirmation": "Nueva-clave-2026" }))
        .await
        .assert_ok();
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "code": "123456" }))
        .await
        .assert_status(410);
    Ok(())
}

#[laravel::test]
fn the_reset_mail_renders_with_an_unescaped_text_link(_app: Application) -> laravel::Result<()> {
    let email = mail::render(ResetPasswordMail {
        url: "http://localhost:8100/reset-password?token=abc&email=a%40b.org".into(),
        minutes: 60,
    })?;
    assert!(email.text().unwrap().contains("token=abc&email=a%40b.org"));
    assert!(email.html().unwrap().contains("Restablecer contraseña"));
    Ok(())
}
