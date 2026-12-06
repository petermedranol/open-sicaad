//! Pruebas de concurrencia REALES: conexiones PostgreSQL independientes, datos CONFIRMADOS (sin la
//! transacción de prueba) y peticiones solapadas. Usan una base aparte (`open_sicaad_conc`) que se
//! reconstruye al empezar. Si se quita el bloqueo o la atomicidad (UPDATE condicional, FOR UPDATE,
//! reserva del intento, consumo del desafío) estas pruebas fallan.
mod common;

use app::jobs::SendPasswordReset;
use app::mail::ResetPasswordMail;
use common::*;
use laravel::mail;
use laravel::testing::prelude::*;

const ROUNDS: usize = 6;

/// IP distinta por petición de reset: el límite por IP (10/min) no es lo que se prueba aquí.
fn ip() -> [u8; 4] {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    [198, 18, (n / 250) as u8, (n % 250) as u8 + 1]
}

fn conc_url() -> Option<String> {
    let base = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .ok()?;
    let (head, _) = base.rsplit_once('/')?;
    Some(format!("{head}/open_sicaad_conc"))
}

fn conc_app() -> Application {
    let mut builder = app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("APP_ENV", "testing"),
        ("BCRYPT_ROUNDS", "8"),
        ("CACHE_STORE", "memory"),
        ("MAIL_MAILER", "log"),
        ("QUEUE_CONNECTION", "sync"),
        ("SESSION_DRIVER", "database"),
        ("SESSION_COOKIE", "open-sicaad-session"),
        ("SESSION_SECURE_COOKIE", "false"),
        ("FRONTEND_URL", "http://localhost:8100"),
        ("CAPTCHA_DRIVER", "none"),
        ("AUTH_IP_ALLOWLIST", ""),
        ("PASSWORD_CHECK_PWNED", "false"),
    ]);
    if let Some(url) = conc_url() {
        builder = builder.with_env("DATABASE_URL", url);
    }
    builder.create()
}

async fn reset_token(app: &Application, email: &str) -> String {
    let mail = mail::fake();
    app.job(SendPasswordReset {
        email: email.to_owned(),
    })
    .await
    .assert_succeeded();
    let url = mail.sent::<ResetPasswordMail>()[0].mailable().url.clone();
    url.split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_owned()
}

fn only_one(statuses: &[u16], winner: u16) -> bool {
    statuses.iter().filter(|s| **s == winner).count() == 1
}

#[laravel::test(app = conc_app)]
async fn concurrent_operations_are_atomic_across_independent_connections(app: Application) -> laravel::Result<()> {
    if conc_url().is_none() {
        eprintln!("sin TEST_DATABASE_URL: se omite la prueba de concurrencia");
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    app::auth::seed::reference_data().await?;

    // A) Replay de TOTP: el mismo código en dos desafíos simultáneos, solo uno gana.
    for round in 0..ROUNDS {
        let email = format!("replay{round}@example.org");
        user(&email, "reader").await?;
        let (secret, _, _) = enroll_two_factor(&app, &email).await;
        let (one, two) = (login(&app, &email, PASSWORD).await, login(&app, &email, PASSWORD).await);
        let code = totp_at(&secret, now_unix() + 30); // paso siguiente: válido por la ventana ±1
        let (a, b) = tokio::join!(
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(&one)
                .json(json!({ "code": code })),
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(&two)
                .json(json!({ "code": code })),
        );
        let statuses = [a.status().as_u16(), b.status().as_u16()];
        assert!(only_one(&statuses, 200), "replay TOTP ronda {round}: {statuses:?}");
    }

    // B) Código de respaldo: el mismo código en dos desafíos, solo uno gana.
    for round in 0..ROUNDS {
        let email = format!("recovery{round}@example.org");
        user(&email, "reader").await?;
        let (_, codes, _) = enroll_two_factor(&app, &email).await;
        let (one, two) = (login(&app, &email, PASSWORD).await, login(&app, &email, PASSWORD).await);
        let (a, b) = tokio::join!(
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(&one)
                .json(json!({ "recovery_code": codes[0] })),
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(&two)
                .json(json!({ "recovery_code": codes[0] })),
        );
        let statuses = [a.status().as_u16(), b.status().as_u16()];
        assert!(
            only_one(&statuses, 200),
            "código de respaldo ronda {round}: {statuses:?}"
        );
    }

    // B2) El MISMO desafío con dos códigos de respaldo distintos válidos: un solo inicio de sesión.
    for round in 0..ROUNDS {
        let email = format!("onechallenge{round}@example.org");
        user(&email, "reader").await?;
        let (_, codes, _) = enroll_two_factor(&app, &email).await;
        let pending = login(&app, &email, PASSWORD).await;
        let (a, b) = tokio::join!(
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(&pending)
                .json(json!({ "recovery_code": codes[0] })),
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(&pending)
                .json(json!({ "recovery_code": codes[1] })),
        );
        let statuses = [a.status().as_u16(), b.status().as_u16()];
        assert!(only_one(&statuses, 200), "mismo desafío ronda {round}: {statuses:?}");
    }

    // C) Dos resets concurrentes con el mismo token: gana uno y su contraseña es la vigente.
    for round in 0..ROUNDS {
        let email = format!("reset{round}@example.org");
        user(&email, "reader").await?;
        let token = reset_token(&app, &email).await;
        let body = |password: &str| json!({ "token": token, "email": email, "password": password, "password_confirmation": password });
        let (a, b) = tokio::join!(
            app.post("/api/auth/reset-password")
                .with_ip(ip())
                .json(body("Primera-clave-2026")),
            app.post("/api/auth/reset-password")
                .with_ip(ip())
                .json(body("Segunda-clave-2026")),
        );
        let (sa, sb) = (a.status().as_u16(), b.status().as_u16());
        assert!(
            only_one(&[sa, sb], 200) && only_one(&[sa, sb], 422),
            "reset ronda {round}: {sa} {sb}"
        );
        let winner = if sa == 200 {
            "Primera-clave-2026"
        } else {
            "Segunda-clave-2026"
        };
        let loser = if sa == 200 {
            "Segunda-clave-2026"
        } else {
            "Primera-clave-2026"
        };
        login(&app, &email, winner).await.assert_ok();
        login(&app, &email, loser).await.assert_status(422);
    }

    // D) Cambio de contraseña vs reset: la contraseña restablecida nunca puede ser pisada por un cambio
    //    que validó la anterior.
    for round in 0..ROUNDS {
        let email = format!("change{round}@example.org");
        user(&email, "reader").await?;
        let session = signed_in(&app, &email).await;
        let token = reset_token(&app, &email).await;
        let (changed, reset) = tokio::join!(
            app.put("/api/me/password").with_cookies_from(&session).json(json!({
                "current_password": PASSWORD, "password": "Cambio-cliente-2026", "password_confirmation": "Cambio-cliente-2026"
            })),
            app.post("/api/auth/reset-password").with_ip(ip()).json(json!({
                "token": token, "email": email, "password": "Restablecida-2026", "password_confirmation": "Restablecida-2026"
            })),
        );
        assert_eq!(reset.status().as_u16(), 200, "ronda {round}");
        login(&app, &email, "Restablecida-2026").await.assert_ok();
        login(&app, &email, "Cambio-cliente-2026").await.assert_status(422);
        // Ninguna sesión previa sobrevive al reset (ni la creada por el cambio, si llegó a confirmarse).
        app.get("/api/me")
            .with_cookies_from(&session)
            .await
            .assert_unauthorized();
        app.get("/api/me")
            .with_cookies_from(&changed)
            .await
            .assert_unauthorized();
    }

    // E) Intentos 2FA concurrentes: el límite (5 por usuario) se reserva de forma atómica antes de verificar.
    {
        let email = "attempts@example.org";
        user(email, "reader").await?;
        enroll_two_factor(&app, email).await;
        let mut pending = Vec::new();
        for _ in 0..10 {
            pending.push(login(&app, email, PASSWORD).await);
        }
        let requests = pending.iter().map(|p| {
            app.post("/api/auth/two-factor-challenge")
                .with_cookies_from(p)
                .json(json!({ "code": "000000" }))
        });
        let responses = futures::future::join_all(requests.map(|request| async move { request.await })).await;
        assert!(responses.iter().all(|r| r.status().as_u16() == 422));
        let invalid = laravel::db::query!("SELECT COUNT(*) FROM auth_events WHERE event = 'two_factor_challenge_failed' AND meta->>'reason' = 'invalid_code' AND email_normalized = {email}")
            .scalar::<i64>()
            .await?
            .unwrap();
        let exceeded = laravel::db::query!("SELECT COUNT(*) FROM auth_events WHERE event = 'two_factor_challenge_failed' AND meta->>'reason' = 'attempts_exceeded' AND email_normalized = {email}")
            .scalar::<i64>()
            .await?
            .unwrap();
        assert_eq!(
            (invalid, exceeded),
            (5, 5),
            "solo 5 intentos se verifican; el resto se rechaza"
        );
    }

    // F) Confirmar 2FA vs reset: o el 2FA queda instalado (200) o no (401), nunca a medias.
    for round in 0..ROUNDS {
        let email = format!("confirm{round}@example.org");
        user(&email, "reader").await?;
        let session = signed_in(&app, &email).await;
        let confirmed = app
            .post("/api/me/confirm-password")
            .with_cookies_from(&session)
            .json(json!({ "password": PASSWORD }))
            .await;
        let enabled = app
            .post("/api/me/two-factor/enable")
            .with_cookies_from(&confirmed)
            .await;
        let secret = enabled.json()["secret"].as_str().unwrap().to_owned();
        let token = reset_token(&app, &email).await;
        let (confirm, reset) = tokio::join!(
            app.post("/api/me/two-factor/confirm").with_cookies_from(&enabled).json(json!({ "code": totp_at(&secret, now_unix()) })),
            app.post("/api/auth/reset-password").with_ip(ip()).json(json!({
                "token": token, "email": email, "password": "Restablecida-2026", "password_confirmation": "Restablecida-2026"
            })),
        );
        assert_eq!(reset.status().as_u16(), 200);
        let installed =
            laravel::db::query!("SELECT two_factor_secret IS NOT NULL FROM users WHERE lower(email) = {email}")
                .scalar::<bool>()
                .await?
                .unwrap();
        assert_eq!(
            installed,
            confirm.status().as_u16() == 200,
            "ronda {round}: confirm {} / instalado {installed}",
            confirm.status()
        );
        let codes = laravel::db::query!("SELECT COUNT(*) FROM two_factor_recovery_codes c JOIN users u ON u.id = c.user_id WHERE lower(u.email) = {email}").scalar::<i64>().await?.unwrap();
        assert_eq!(
            codes,
            if installed { 10 } else { 0 },
            "códigos de respaldo completos o ninguno"
        );
    }
    Ok(())
}
