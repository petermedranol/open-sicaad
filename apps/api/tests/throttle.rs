mod common;

use common::*;
use laravel::testing::prelude::*;

// Regla 9: frenado sin bloquear cuentas ajenas.

#[laravel::test]
async fn per_ip_hard_block_escalates_and_other_ips_are_unaffected(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    for n in 0..20 {
        login_from(
            &app,
            &format!("nadie{n}@example.org"),
            "mala-contraseña-1",
            [198, 51, 100, 7],
        )
        .await
        .assert_status(422);
    }
    let blocked = login_from(&app, "a@example.org", PASSWORD, [198, 51, 100, 7]).await;
    blocked.assert_too_many_requests().assert_header_present("retry-after");
    // Otra IP no se ve afectada.
    login_from(&app, "a@example.org", PASSWORD, [198, 51, 100, 8])
        .await
        .assert_ok();
    // El bloqueo vence a los 15 minutos.
    app.travel(16.minutes());
    login_from(&app, "a@example.org", PASSWORD, [198, 51, 100, 7])
        .await
        .assert_ok();
    assert!(audit_count("lockout").await >= 1);
    Ok(())
}

#[laravel::test]
async fn per_ip_second_tier_blocks_for_an_hour(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    // 50 fallos en 60 minutos, repartidos para no activar siempre el primer nivel.
    for n in 0..50 {
        if n % 15 == 14 {
            app.travel(16.minutes());
        }
        login_from(
            &app,
            &format!("nadie{n}@example.org"),
            "mala-contraseña-1",
            [198, 51, 100, 9],
        )
        .await;
    }
    login_from(&app, "a@example.org", PASSWORD, [198, 51, 100, 9])
        .await
        .assert_too_many_requests();
    app.travel(20.minutes());
    login_from(&app, "a@example.org", PASSWORD, [198, 51, 100, 9])
        .await
        .assert_too_many_requests();
    app.travel(61.minutes());
    login_from(&app, "a@example.org", PASSWORD, [198, 51, 100, 9])
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn account_plus_ip_blocks_only_that_pair(app: Application) -> laravel::Result<()> {
    user("victima@example.org", "reader").await?;
    for _ in 0..5 {
        login_from(&app, "victima@example.org", "mala-contraseña-1", [203, 0, 114, 1])
            .await
            .assert_status(422);
    }
    // Esa pareja queda frenada incluso con la contraseña buena (mismo 422 genérico)...
    login_from(&app, "victima@example.org", PASSWORD, [203, 0, 114, 1])
        .await
        .assert_status(422)
        .assert_json(json!({ "message": "Credenciales inválidas" }));
    // ...pero la víctima entra desde otra IP.
    login_from(&app, "victima@example.org", PASSWORD, [203, 0, 114, 2])
        .await
        .assert_ok();
    // Y un login correcto limpia los contadores de la cuenta.
    login_from(&app, "victima@example.org", PASSWORD, [203, 0, 114, 1])
        .await
        .assert_ok();
    Ok(())
}

/// IPs distintas con 2 fallos cada una (no activa el bloqueo de pareja) hasta `failures` fallos.
async fn spread_failures(app: &Application, email: &str, failures: u8) {
    for n in 0..failures {
        login_from(app, email, "mala-contraseña-1", [203, 0, 115, n / 2]).await;
    }
}

fn slow_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("AUTH_ACCOUNT_DELAY_UNIT_MS", "120"),
            ("AUTH_ACCOUNT_DELAY_CAP_MS", "480"),
        ])
        .create()
}

#[laravel::test(app = slow_app)]
async fn account_pressure_progression_is_1_2_4_with_a_cap(app: Application) -> laravel::Result<()> {
    user("victima@example.org", "reader").await?;
    // Menos de 10 fallos: sin presión.
    spread_failures(&app, "victima@example.org", 9).await;
    assert_eq!(
        app::auth::throttle::account_pressure("victima@example.org")
            .await?
            .delay_ms,
        0
    );
    // 10, 11, 12, 13 fallos: 1x, 2x, 4x y tope (unidad 120 ms, tope 480 ms).
    let mut delays = Vec::new();
    for n in 9..13u8 {
        login_from(
            &app,
            "victima@example.org",
            "mala-contraseña-1",
            [203, 0, 115, n / 2 + 20],
        )
        .await;
        delays.push(
            app::auth::throttle::account_pressure("victima@example.org")
                .await?
                .delay_ms,
        );
    }
    assert_eq!(delays, vec![120, 240, 480, 480]);
    Ok(())
}

#[laravel::test(app = slow_app)]
async fn the_delay_is_applied_equally_to_good_and_bad_passwords(app: Application) -> laravel::Result<()> {
    user("victima@example.org", "reader").await?;
    user("tranquila@example.org", "reader").await?;
    spread_failures(&app, "victima@example.org", 12).await;
    let ms = |started: std::time::Instant| started.elapsed().as_millis();

    // Sin presión (otra cuenta): rápido, con la contraseña buena y con la mala.
    let started = std::time::Instant::now();
    login_from(&app, "tranquila@example.org", PASSWORD, [198, 51, 102, 1])
        .await
        .assert_ok();
    login_from(&app, "tranquila@example.org", "mala-contraseña-1", [198, 51, 102, 2])
        .await
        .assert_status(422);
    let baseline = ms(started);
    assert!(baseline < 240, "sin presión no debe haber demora: {baseline} ms");

    // Con presión: ambas esperan la demora (≥ 2 × 120 ms por cada una, con tope 480).
    let started = std::time::Instant::now();
    login_from(&app, "victima@example.org", "mala-contraseña-1", [198, 51, 102, 3])
        .await
        .assert_status(422);
    let bad = ms(started);
    let started = std::time::Instant::now();
    login_from(&app, "victima@example.org", PASSWORD, [198, 51, 102, 4])
        .await
        .assert_ok();
    let good = ms(started);
    assert!(bad >= 400, "contraseña mala sin demora: {bad} ms");
    assert!(good >= 400, "contraseña buena sin demora: {good} ms");
    Ok(())
}

fn captcha_app() -> Application {
    app::testing::configure()
        .with_envs([("CAPTCHA_DRIVER", "hcaptcha"), ("CAPTCHA_SECRET", "s")])
        .create()
}

#[laravel::test(app = captcha_app)]
async fn account_pressure_requires_captcha_when_a_driver_exists(app: Application) -> laravel::Result<()> {
    user("victima@example.org", "reader").await?;
    let _http = laravel::http::client::fake().with("hcaptcha.com/*", json!({ "success": true }));
    for n in 0..6u8 {
        for _ in 0..2 {
            app.post("/api/auth/login")
                .with_ip([203, 0, 116, n])
                .json(json!({ "email": "victima@example.org", "password": "mala-contraseña-1", "captcha_token": "t" }))
                .await;
        }
    }
    // Sin token: captcha_required; con token y contraseña buena: entra (nunca se bloquea).
    app.post("/api/auth/login")
        .with_ip([203, 0, 116, 99])
        .json(json!({ "email": "victima@example.org", "password": PASSWORD }))
        .await
        .assert_json(json!({ "captcha_required": true }));
    app.post("/api/auth/login")
        .with_ip([203, 0, 116, 99])
        .json(json!({ "email": "victima@example.org", "password": PASSWORD, "captcha_token": "t" }))
        .await
        .assert_ok();
    Ok(())
}

fn allowlist_app() -> Application {
    app::testing::configure()
        .with_env("AUTH_IP_ALLOWLIST", "203.0.113.0/24, 2001:db8::/32")
        .create()
}

#[laravel::test(app = allowlist_app)]
async fn allowlisted_ips_skip_the_ip_throttle(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    for n in 0..30 {
        login_from(
            &app,
            &format!("nadie{n}@example.org"),
            "mala-contraseña-1",
            [203, 0, 113, 5],
        )
        .await;
    }
    login_from(&app, "a@example.org", PASSWORD, [203, 0, 113, 5])
        .await
        .assert_ok();
    // Fuera de la lista sí se bloquea.
    for n in 0..20 {
        login_from(
            &app,
            &format!("nadie{n}@example.org"),
            "mala-contraseña-1",
            [203, 0, 112, 5],
        )
        .await;
    }
    login_from(&app, "a@example.org", PASSWORD, [203, 0, 112, 5])
        .await
        .assert_too_many_requests();
    Ok(())
}

#[laravel::test]
async fn forgot_password_is_never_blocked_by_login_failures_but_has_its_own_limits(
    app: Application,
) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    for n in 0..20 {
        login_from(
            &app,
            &format!("nadie{n}@example.org"),
            "mala-contraseña-1",
            [198, 51, 101, 1],
        )
        .await;
    }
    login_from(&app, "a@example.org", PASSWORD, [198, 51, 101, 1])
        .await
        .assert_too_many_requests();
    let forgot = |email: String| {
        let app = &app;
        async move {
            app.post("/api/auth/forgot-password")
                .with_ip([198, 51, 101, 1])
                .json(json!({ "email": email }))
                .await
        }
    };
    // Spec 01 #10: 3/min por correo+IP.
    for _ in 0..3 {
        forgot("a@example.org".into()).await.assert_ok();
    }
    forgot("a@example.org".into()).await.assert_too_many_requests();
    // 20/h por IP: otros correos siguen contando para la IP.
    for n in 0..17 {
        forgot(format!("otro{n}@example.org")).await.assert_ok();
    }
    forgot("ultimo@example.org".into()).await.assert_too_many_requests();
    Ok(())
}
