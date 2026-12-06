mod common;

use app::auth::twofactor;
use common::*;
use laravel::testing::prelude::*;

// Reglas 12–17.

#[laravel::test]
async fn enrollment_needs_a_recent_password_confirmation_and_never_exposes_the_seed_again(
    app: Application,
) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;

    app.post("/api/me/two-factor/enable")
        .with_cookies_from(&session)
        .await
        .assert_status(423)
        .assert_json(json!({ "code": "password_confirmation_required" }));
    app.post("/api/me/confirm-password")
        .with_cookies_from(&session)
        .json(json!({ "password": "incorrecta-1234" }))
        .await
        .assert_status(422);
    let confirmed = app
        .post("/api/me/confirm-password")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD }))
        .await;
    confirmed.assert_no_content();

    let enabled = app
        .post("/api/me/two-factor/enable")
        .with_cookies_from(&confirmed)
        .await;
    enabled.assert_ok().assert_json_structure(json!(["qr_svg", "secret"]));
    assert!(enabled.json()["qr_svg"].as_str().unwrap().contains("<svg"));
    let secret = enabled.json()["secret"].as_str().unwrap().to_owned();
    // El secreto pendiente vive en la sesión, no en `users`.
    assert_eq!(
        laravel::db::query!("SELECT two_factor_secret FROM users WHERE id = {id}")
            .scalar::<Option<String>>()
            .await?,
        Some(None)
    );

    app.post("/api/me/two-factor/confirm")
        .with_cookies_from(&enabled)
        .json(json!({ "code": "000000" }))
        .await
        .assert_status(422);
    let confirm = app
        .post("/api/me/two-factor/confirm")
        .with_cookies_from(&enabled)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await;
    confirm.assert_ok();
    let codes = confirm.json()["recovery_codes"].as_array().unwrap().clone();
    assert_eq!(codes.len(), 10);

    // El secreto se guarda cifrado; los códigos de respaldo, hasheados.
    let stored = laravel::db::query!("SELECT two_factor_secret FROM users WHERE id = {id}")
        .scalar::<String>()
        .await?
        .unwrap();
    assert_ne!(stored, secret);
    assert_eq!(twofactor::decrypt_secret(&stored)?, secret);
    let hashes = laravel::db::query!("SELECT code_hash FROM two_factor_recovery_codes WHERE user_id = {id}")
        .select_as::<String>()
        .await?;
    assert_eq!(hashes.len(), 10);
    for code in &codes {
        assert!(!hashes.iter().any(|hash| hash == code.as_str().unwrap()));
    }

    // No existe un endpoint para volver a leer la semilla ni los códigos.
    for path in [
        "/api/me/two-factor",
        "/api/me/two-factor/enable",
        "/api/me/two-factor/recovery-codes",
        "/api/me/two-factor/secret",
        "/api/me/two-factor/qr-code",
    ] {
        let response = app.get(path).with_cookies_from(&confirm).await;
        assert!(
            matches!(response.status().as_u16(), 404 | 405),
            "{path} -> {}",
            response.status()
        );
    }
    app.get("/api/me")
        .with_cookies_from(&confirm)
        .await
        .assert_json(json!({ "two_factor": { "enabled": true, "satisfied": true } }));
    Ok(())
}

#[laravel::test]
async fn confirming_closes_the_other_sessions_and_bumps_auth_version(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let other = signed_in(&app, "a@example.org").await;
    let version = laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
        .scalar::<i32>()
        .await?
        .unwrap();
    let (_, _, current) = enroll_two_factor(&app, "a@example.org").await;
    assert_eq!(
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await?,
        Some(version + 1)
    );
    app.get("/api/me").with_cookies_from(&other).await.assert_unauthorized();
    app.get("/api/me").with_cookies_from(&current).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn login_requires_the_challenge_and_the_challenge_is_single_use(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let (secret, _, _) = enroll_two_factor(&app, "a@example.org").await;
    app.travel(31.seconds());

    let pending = login(&app, "a@example.org", PASSWORD).await;
    pending
        .assert_ok()
        .assert_json(json!({ "two_factor_required": true }))
        .assert_guest();
    app.get("/api/me")
        .with_cookies_from(&pending)
        .await
        .assert_unauthorized();

    let code = totp_at(&secret, now_unix());
    let done = app
        .post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "code": code }))
        .await;
    done.assert_ok()
        .assert_json(json!({ "user": { "email": "a@example.org" } }));
    assert_ne!(
        pending.cookie("open-sicaad-session"),
        done.cookie("open-sicaad-session"),
        "regenera la sesión al completar el login"
    );
    app.get("/api/me").with_cookies_from(&done).await.assert_ok();

    // El desafío se consumió: reutilizarlo da 410.
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "code": code }))
        .await
        .assert_status(410);
    Ok(())
}

#[laravel::test]
async fn a_repeated_totp_code_is_rejected_by_the_atomic_anti_replay(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let (secret, _, _) = enroll_two_factor(&app, "a@example.org").await;
    app.travel(31.seconds());
    let code = totp_at(&secret, now_unix());

    let first = login(&app, "a@example.org", PASSWORD).await;
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&first)
        .json(json!({ "code": code }))
        .await
        .assert_ok();
    let second = login(&app, "a@example.org", PASSWORD).await;
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&second)
        .json(json!({ "code": code }))
        .await
        .assert_status(422);

    // A nivel de servicio: el mismo paso solo se consume una vez, aun en paralelo.
    let step = now_unix() / 30 + 5;
    let (a, b) = tokio::join!(twofactor::consume_step(id, step), twofactor::consume_step(id, step));
    assert_eq!([a?, b?].iter().filter(|ok| **ok).count(), 1);
    assert!(!twofactor::consume_step(id, step - 1).await?);
    Ok(())
}

#[laravel::test]
async fn recovery_codes_work_once_and_are_audited_without_the_code(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let (_, codes, _) = enroll_two_factor(&app, "a@example.org").await;
    let code = codes[0].clone();

    let pending = login(&app, "a@example.org", PASSWORD).await;
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "recovery_code": code }))
        .await
        .assert_ok();
    let again = login(&app, "a@example.org", PASSWORD).await;
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&again)
        .json(json!({ "recovery_code": code }))
        .await
        .assert_status(422);

    // Consumo atómico: dos intentos en paralelo del mismo código, uno gana.
    let (a, b) = tokio::join!(
        twofactor::consume_recovery_code(id, &codes[1]),
        twofactor::consume_recovery_code(id, &codes[1])
    );
    assert_eq!([a?, b?].iter().filter(|ok| **ok).count(), 1);

    assert_eq!(audit_count("two_factor_recovery_used").await, 1);
    let meta = laravel::db::query!("SELECT meta::text FROM auth_events WHERE event = 'two_factor_recovery_used'")
        .scalar::<String>()
        .await?
        .unwrap();
    assert!(!meta.contains(&code));
    Ok(())
}

#[laravel::test]
async fn the_challenge_expires_after_five_minutes(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let (secret, _, _) = enroll_two_factor(&app, "a@example.org").await;
    app.travel(31.seconds());
    let pending = login(&app, "a@example.org", PASSWORD).await;
    app.travel(6.minutes());
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await
        .assert_status(410)
        .assert_json(json!({ "code": "challenge_expired" }));
    Ok(())
}

#[laravel::test]
async fn five_failed_attempts_per_user_invalidate_the_challenge_even_across_sessions(
    app: Application,
) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let (secret, _, _) = enroll_two_factor(&app, "a@example.org").await;
    app.travel(31.seconds());

    // 3 intentos en una sesión y 2 en otra: el límite es por usuario, no por sesión.
    let one = login(&app, "a@example.org", PASSWORD).await;
    for _ in 0..3 {
        app.post("/api/auth/two-factor-challenge")
            .with_cookies_from(&one)
            .json(json!({ "code": "000000" }))
            .await
            .assert_status(422);
    }
    let two = login(&app, "a@example.org", PASSWORD).await;
    for _ in 0..2 {
        app.post("/api/auth/two-factor-challenge")
            .with_cookies_from(&two)
            .json(json!({ "code": "000000" }))
            .await
            .assert_status(422);
    }
    // Superado: el desafío se invalida, aunque el código sea bueno.
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&two)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await
        .assert_status(422);
    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&two)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await
        .assert_status(410);
    assert!(audit_count("two_factor_challenge_failed").await >= 5);
    let pair = laravel::db::query!("SELECT COUNT(*) FROM login_throttles WHERE scope = 'account_ip'")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert!(pair >= 1, "el fallo cuenta como fallo de cuenta+IP");
    let _ = id;
    Ok(())
}

#[laravel::test]
async fn replacing_disabling_and_regenerating_need_password_and_a_current_code(
    app: Application,
) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let (secret, _, session) = enroll_two_factor(&app, "a@example.org").await;

    app.post("/api/me/two-factor/recovery-codes")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD }))
        .await
        .assert_status(422);
    app.post("/api/me/two-factor/recovery-codes")
        .with_cookies_from(&session)
        .json(json!({ "password": "mala", "code": "123456" }))
        .await
        .assert_status(422);
    app.travel(31.seconds());
    let regenerated = app
        .post("/api/me/two-factor/recovery-codes")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD, "code": totp_at(&secret, now_unix()) }))
        .await;
    regenerated.assert_ok();
    assert_eq!(regenerated.json()["recovery_codes"].as_array().unwrap().len(), 10);

    app.delete("/api/me/two-factor")
        .with_cookies_from(&regenerated)
        .json(json!({ "password": PASSWORD, "code": "000000" }))
        .await
        .assert_status(422);
    app.travel(31.seconds());
    let disabled = app
        .delete("/api/me/two-factor")
        .with_cookies_from(&regenerated)
        .json(json!({ "password": PASSWORD, "code": totp_at(&secret, now_unix()) }))
        .await;
    disabled.assert_no_content();
    assert_eq!(
        laravel::db::query!("SELECT two_factor_secret FROM users WHERE id = {id}")
            .scalar::<Option<String>>()
            .await?,
        Some(None)
    );
    login(&app, "a@example.org", PASSWORD)
        .await
        .assert_json(json!({ "two_factor_required": false }));
    Ok(())
}

// Regla 17: 2FA obligatorio para super_admin.

#[laravel::test]
async fn super_admin_without_two_factor_can_only_reach_profile_routes(app: Application) -> laravel::Result<()> {
    sup().await?;
    let session = signed_in(&app, "root@example.org").await;
    app.get("/api/me")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_json(json!({ "two_factor": { "enabled": false, "required": true, "satisfied": false } }));
    app.get("/api/me/sessions")
        .with_cookies_from(&session)
        .await
        .assert_ok();
    for path in ["/api/auth/verify", "/api/admin/auth-events"] {
        app.get(path)
            .with_cookies_from(&session)
            .await
            .assert_forbidden()
            .assert_json(json!({ "code": "two_factor_required" }));
    }
    Ok(())
}

async fn sup() -> laravel::Result<i64> {
    user("root@example.org", "super_admin").await
}

#[laravel::test]
async fn super_admin_with_two_factor_needs_it_in_the_current_session(app: Application) -> laravel::Result<()> {
    sup().await?;
    let (secret, _, enrolled) = enroll_two_factor(&app, "root@example.org").await;
    // La sesión que enroló el 2FA lo tiene satisfecho.
    app.get("/api/auth/verify")
        .with_cookies_from(&enrolled)
        .await
        .assert_no_content();

    // Una sesión nueva sin pasar el desafío no puede ni entrar...
    app.travel(31.seconds());
    let pending = login(&app, "root@example.org", PASSWORD).await;
    app.get("/api/auth/verify")
        .with_cookies_from(&pending)
        .await
        .assert_unauthorized();
    // ...y tras el desafío sí.
    let done = app
        .post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await;
    done.assert_ok();
    app.get("/api/auth/verify")
        .with_cookies_from(&done)
        .await
        .assert_no_content();

    // Sesión autenticada sin `two_factor_passed_at` (p. ej. creada antes): 403.
    let id = laravel::db::query!("SELECT id FROM users WHERE email = 'root@example.org'")
        .scalar::<i64>()
        .await?
        .unwrap();
    let user = app::auth::users::find(id).await?.unwrap();
    app.get("/api/auth/verify")
        .acting_as(&user)
        .with_session(json!({ "auth_version": user.auth_version }))
        .await
        .assert_forbidden()
        .assert_json(json!({ "code": "two_factor_required" }));
    Ok(())
}

// Correcciones de la revisión.

#[laravel::test]
async fn a_correct_password_with_two_factor_pending_does_not_clear_the_login_counters(
    app: Application,
) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let (secret, _, _) = enroll_two_factor(&app, "a@example.org").await;
    app.travel(31.seconds());
    for _ in 0..3 {
        login(&app, "a@example.org", "mala-contraseña-1")
            .await
            .assert_status(422);
    }
    let failures = || async {
        laravel::db::query!("SELECT COALESCE(SUM(failures), 0)::bigint FROM login_throttles WHERE scope = 'account_ip'")
            .scalar::<i64>()
            .await
    };
    assert_eq!(failures().await?, Some(3));

    let pending = login(&app, "a@example.org", PASSWORD).await;
    pending.assert_ok().assert_json(json!({ "two_factor_required": true }));
    assert_eq!(
        failures().await?,
        Some(3),
        "la contraseña correcta con 2FA pendiente no limpia contadores"
    );

    app.post("/api/auth/two-factor-challenge")
        .with_cookies_from(&pending)
        .json(json!({ "code": totp_at(&secret, now_unix()) }))
        .await
        .assert_ok();
    assert_eq!(failures().await?, Some(0), "se limpian al completar la autenticación");
    Ok(())
}

#[laravel::test]
async fn starting_a_challenge_logs_out_the_previous_session(app: Application) -> laravel::Result<()> {
    user("uno@example.org", "reader").await?;
    user("dos@example.org", "reader").await?;
    enroll_two_factor(&app, "dos@example.org").await;
    let uno = signed_in(&app, "uno@example.org").await;
    app.get("/api/me").with_cookies_from(&uno).await.assert_ok();

    // Con la cookie autenticada de "uno" se inicia un login de "dos" que exige 2FA.
    let pending = app
        .post("/api/auth/login")
        .with_cookies_from(&uno)
        .json(json!({ "email": "dos@example.org", "password": PASSWORD }))
        .await;
    pending.assert_ok().assert_json(json!({ "two_factor_required": true }));
    app.get("/api/me")
        .with_cookies_from(&pending)
        .await
        .assert_unauthorized();
    app.get("/api/me").with_cookies_from(&uno).await.assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn recovery_code_use_is_audited_in_every_security_flow(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let (_, codes, session) = enroll_two_factor(&app, "a@example.org").await;

    // Regenerar con un código de respaldo.
    let regenerated = app
        .post("/api/me/two-factor/recovery-codes")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD, "code": codes[0] }))
        .await;
    regenerated.assert_ok();
    assert_eq!(audit_count("two_factor_recovery_used").await, 1);
    // El código ya consumido no sirve; uno nuevo desactiva el 2FA.
    app.delete("/api/me/two-factor")
        .with_cookies_from(&regenerated)
        .json(json!({ "password": PASSWORD, "code": codes[0] }))
        .await
        .assert_status(422);
    let fresh = regenerated.json()["recovery_codes"][0].as_str().unwrap().to_owned();
    app.delete("/api/me/two-factor")
        .with_cookies_from(&regenerated)
        .json(json!({ "password": PASSWORD, "code": fresh }))
        .await
        .assert_no_content();
    assert_eq!(audit_count("two_factor_recovery_used").await, 2);
    let metas = laravel::db::query!(
        "SELECT string_agg(meta::text, ' ') FROM auth_events WHERE event = 'two_factor_recovery_used'"
    )
    .scalar::<String>()
    .await?
    .unwrap();
    assert!(!metas.contains(&fresh) && !metas.contains(&codes[0]));
    Ok(())
}

#[laravel::test]
async fn replacing_two_factor_with_a_recovery_code_is_audited(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let (_, codes, session) = enroll_two_factor(&app, "a@example.org").await;
    let confirmed = app
        .post("/api/me/confirm-password")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD }))
        .await;
    app.post("/api/me/two-factor/enable")
        .with_cookies_from(&confirmed)
        .json(json!({ "password": PASSWORD, "code": codes[2] }))
        .await
        .assert_ok();
    assert_eq!(audit_count("two_factor_recovery_used").await, 1);
    Ok(())
}
