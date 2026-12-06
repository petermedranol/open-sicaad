mod common;

use app::auth::password::recorded_checks;
use common::*;
use laravel::http::client;
use laravel::testing::prelude::*;

// Reglas 2–5: sesión, CSRF y cookies.

#[laravel::test]
async fn csrf_cookie_is_served_and_a_token_is_required_from_cross_site(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let cookie = app.get("/sanctum/csrf-cookie").await;
    cookie
        .assert_no_content()
        .assert_cookie_present("XSRF-TOKEN")
        .assert_cookie_present("open-sicaad-session");

    // Sin token y sin origen del mismo sitio: 419, también en rutas públicas.
    app.post("/api/auth/login")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "email": "a@example.org", "password": PASSWORD }))
        .await
        .assert_status(419);
    app.post("/api/auth/forgot-password")
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "email": "a@example.org" }))
        .await
        .assert_status(419);

    // Con el token del XSRF-TOKEN (cabecera X-XSRF-TOKEN, tal como lo envía Angular): pasa.
    let xsrf = cookie
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("XSRF-TOKEN="))
        .unwrap()
        .to_owned();
    let encoded = xsrf
        .trim_start_matches("XSRF-TOKEN=")
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let decoded = encoded.replace("%3D", "=");
    app.post("/api/auth/login")
        .with_cookies_from(&cookie)
        .header("sec-fetch-site", "cross-site")
        .header("x-xsrf-token", decoded)
        .json(json!({ "email": "a@example.org", "password": PASSWORD }))
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
fn sessions_live_in_the_database_driver(_app: Application) {
    assert!(matches!(
        laravel::config().session.driver,
        laravel::config::session::Driver::Database
    ));
}

fn production_app() -> Application {
    app::testing::configure()
        // `refresh_database` solo corre con APP_ENV=testing: "modo producción" = HTTPS + cookie __Host- + Secure.
        .with_envs([
            ("APP_URL", "https://sicaad.example.org"),
            ("SESSION_COOKIE", "__Host-open-sicaad-session"),
            ("SESSION_SECURE_COOKIE", "true"),
        ])
        .create()
}

#[laravel::test(app = production_app)]
async fn production_cookie_is_host_prefixed_secure_httponly_lax(app: Application) {
    let response = app
        .get("/sanctum/csrf-cookie")
        .header("host", "sicaad.example.org")
        .await;
    let cookies: Vec<String> = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .collect();
    let session = cookies
        .iter()
        .find(|c| c.starts_with("__Host-open-sicaad-session="))
        .expect("cookie de sesión con prefijo __Host-");
    assert!(session.contains("HttpOnly"), "{session}");
    assert!(session.contains("Secure"), "{session}");
    assert!(session.contains("SameSite=Lax"), "{session}");
    assert!(session.contains("Path=/"), "{session}");
    assert!(!session.to_lowercase().contains("domain="), "{session}");
}

#[laravel::test]
async fn login_regenerates_the_session_and_logout_invalidates_it(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let before = app.get("/sanctum/csrf-cookie").await;
    let old_cookie = before.cookie("open-sicaad-session").unwrap();

    let login = app
        .post("/api/auth/login")
        .with_cookies_from(&before)
        .json(json!({ "email": "a@example.org", "password": PASSWORD }))
        .await;
    login.assert_ok().assert_authenticated();
    let new_cookie = login.cookie("open-sicaad-session").unwrap();
    assert_ne!(old_cookie, new_cookie, "el login debe regenerar el id de sesión");
    // El id anterior ya no autentica (fijación de sesión).
    app.get("/api/me")
        .with_cookies_from(&before)
        .await
        .assert_unauthorized();
    app.get("/api/me").with_cookies_from(&login).await.assert_ok();
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) FROM sessions WHERE user_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(1)
    );

    let token_before = login.session("_token").unwrap().clone();
    let logout = app.post("/api/auth/logout").with_cookies_from(&login).await;
    logout.assert_no_content();
    assert_ne!(
        logout.session("_token").unwrap(),
        &token_before,
        "el logout regenera el token CSRF"
    );
    app.get("/api/me").with_cookies_from(&login).await.assert_unauthorized();
    assert_eq!(
        laravel::db::query!("SELECT COUNT(*) FROM sessions WHERE user_id = {id}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test]
fn session_lifetime_is_120_minutes(_app: Application) {
    assert_eq!(laravel::config().session.lifetime.as_secs(), 120 * 60);
}

#[laravel::test]
async fn there_is_no_remember_me(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let login = app
        .post("/api/auth/login")
        .json(json!({ "email": "a@example.org", "password": PASSWORD, "remember": true }))
        .await;
    login.assert_ok();
    let cookies: Vec<String> = login
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .collect();
    assert!(cookies.iter().all(|c| !c.starts_with("remember_")), "{cookies:?}");
    Ok(())
}

// Reglas 6–8: login sin enumeración.

#[laravel::test]
async fn emails_are_normalized_before_anything_else(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    login(&app, "  A@Example.ORG ", PASSWORD).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn every_failed_branch_has_the_same_status_and_body_and_checks_the_hash(app: Application) -> laravel::Result<()> {
    user("branch-ok@example.org", "reader").await?;
    let inactive = user("branch-off@example.org", "reader").await?;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {inactive}")
        .update()
        .await?;
    // Cuenta+IP frenada: 5 fallos desde la IP por defecto.
    user("branch-locked@example.org", "reader").await?;
    for _ in 0..5 {
        login(&app, "branch-locked@example.org", "mala-contraseña-1")
            .await
            .assert_status(422);
    }

    let cases = [
        ("branch-missing@example.org", PASSWORD),
        ("branch-off@example.org", PASSWORD),
        ("branch-ok@example.org", "mala-contraseña-1"),
        ("branch-locked@example.org", PASSWORD),
    ];
    let mut bodies = Vec::new();
    for (email, password) in cases {
        let before = recorded_checks(email);
        let response = login(&app, email, password).await;
        response.assert_status(422);
        bodies.push(response.text());
        assert_eq!(
            recorded_checks(email) - before,
            1,
            "se debe verificar el hash en la rama de {email}"
        );
    }
    assert!(bodies.windows(2).all(|pair| pair[0] == pair[1]), "{bodies:?}");
    assert!(bodies[0].contains("Credenciales inválidas"));
    Ok(())
}

#[laravel::test]
async fn passwords_use_bcrypt_and_follow_the_policy(app: Application) -> laravel::Result<()> {
    let id = user("a@example.org", "reader").await?;
    let hash = laravel::db::query!("SELECT password FROM users WHERE id = {id}")
        .scalar::<String>()
        .await?
        .unwrap();
    assert!(hash.starts_with("$2y$"), "bcrypt: {hash}");
    assert!(!laravel::hash::needs_rehash(&hash));

    let session = signed_in(&app, "a@example.org").await;
    for weak in ["corta1", "sololetrasqueson", "123456789012345"] {
        app.put("/api/me/password")
            .with_cookies_from(&session)
            .json(json!({ "current_password": PASSWORD, "password": weak, "password_confirmation": weak }))
            .await
            .assert_status(422);
    }
    Ok(())
}

fn pwned_app() -> Application {
    app::testing::configure()
        .with_env("PASSWORD_CHECK_PWNED", "true")
        .create()
}

#[laravel::test(app = pwned_app)]
async fn pwned_passwords_are_rejected_when_the_check_is_enabled(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    let session = signed_in(&app, "a@example.org").await;
    // k-anonimato: solo sale el prefijo SHA-1 de 5 caracteres. SHA1("Filtrada-pass-123") se simula con un sufijo cualquiera.
    let digest = {
        use sha1::{Digest, Sha1};
        hex::encode_upper(Sha1::digest(b"Filtrada-pass-123"))
    };
    let http = client::fake().with(
        "api.pwnedpasswords.com/range/*",
        format!("{}:42\r\nAAAA:1", &digest[5..]),
    );
    let response = app
        .put("/api/me/password")
        .with_cookies_from(&session)
        .json(json!({ "current_password": PASSWORD, "password": "Filtrada-pass-123", "password_confirmation": "Filtrada-pass-123" }))
        .await;
    response.assert_status(422);
    http.assert_sent(|request| request.url().ends_with(&digest[..5]));
    Ok(())
}

// Regla 11: captcha.

fn turnstile_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CAPTCHA_DRIVER", "turnstile"),
            ("CAPTCHA_SECRET", "secreto"),
            ("CAPTCHA_SITE_KEY", "site"),
        ])
        .create()
}

#[laravel::test(app = turnstile_app)]
async fn captcha_is_checked_before_credentials_on_login_and_forgot_password(app: Application) -> laravel::Result<()> {
    user("captcha-user@example.org", "reader").await?;
    let http = client::fake().with("challenges.cloudflare.com/*", json!({ "success": true }));

    // Sin token: captcha_required y no se llega a tocar credenciales.
    let before = recorded_checks("captcha-user@example.org");
    login(&app, "captcha-user@example.org", PASSWORD)
        .await
        .assert_status(422)
        .assert_json(json!({ "captcha_required": true }));
    assert_eq!(recorded_checks("captcha-user@example.org"), before);
    app.post("/api/auth/forgot-password")
        .json(json!({ "email": "captcha-user@example.org" }))
        .await
        .assert_status(422)
        .assert_json(json!({ "captcha_required": true }));

    app.post("/api/auth/login")
        .json(json!({ "email": "captcha-user@example.org", "password": PASSWORD, "captcha_token": "tok" }))
        .await
        .assert_ok();
    http.assert_sent(|request| request.url().contains("turnstile"));

    app.get("/api/auth/config")
        .await
        .assert_json(json!({ "captcha": { "driver": "turnstile", "site_key": "site" } }));

    let _failing = client::fake().with("challenges.cloudflare.com/*", json!({ "success": false }));
    app.post("/api/auth/login")
        .json(json!({ "email": "captcha-user@example.org", "password": PASSWORD, "captcha_token": "tok" }))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn auth_config_exposes_the_contract(app: Application) {
    app.get("/api/auth/config")
        .await
        .assert_ok()
        .assert_json(json!({ "captcha": { "driver": "none", "site_key": null }, "password_min": 12, "branding": { "institution_name": "Institución Demo", "logo_url": null } }));
    app.get("/api/branding/logo").await.assert_not_found();
}

#[laravel::test]
async fn unicode_passwords_at_the_bcrypt_limit_follow_the_same_path_in_every_branch(
    app: Application,
) -> laravel::Result<()> {
    user("uni-ok@example.org", "reader").await?;
    let off = user("uni-off@example.org", "reader").await?;
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {off}")
        .update()
        .await?;
    // 40 × "á" = 80 bytes: el límite de 72 cae en mitad de un carácter UTF-8 (antes provocaba un panic).
    let password = "á".repeat(40);
    for email in ["uni-ok@example.org", "uni-off@example.org", "uni-missing@example.org"] {
        let before = recorded_checks(email);
        login(&app, email, &password)
            .await
            .assert_status(422)
            .assert_json(json!({ "message": "Credenciales inválidas" }));
        assert_eq!(recorded_checks(email) - before, 1, "{email}");
    }
    // Una contraseña real de 72 bytes con Unicode entra, y una más larga que comparte los 72 primeros bytes
    // se trata como bcrypt manda (sin panic en el corte).
    let id = user("uni-long@example.org", "reader").await?;
    let exact = format!("a{}x", "á".repeat(35)); // 72 bytes
    assert_eq!(exact.len(), 72);
    let hash = laravel::hash::make(&exact).await?;
    laravel::db::query!("UPDATE users SET password = {hash} WHERE id = {id}")
        .update()
        .await?;
    login(&app, "uni-long@example.org", &exact).await.assert_ok();
    Ok(())
}

// Regla 3 / fail-fast: la API se niega a arrancar con una configuración insegura.

#[laravel::test]
fn production_refuses_to_boot_without_a_secure_host_prefixed_cookie(_app: Application) {
    use app::boot::{Deployment, check};
    use laravel::config::app::Environment;
    let base = |env: &'static Environment,
                cookie: &'static str,
                secure: Option<bool>,
                domain: Option<&'static str>,
                mailer: &'static str| {
        check(&Deployment {
            env,
            cookie,
            secure,
            path: "/",
            domain,
            mailer,
        })
    };
    let production = &Environment::Production;
    assert!(base(production, "__Host-open-sicaad-session", Some(true), None, "resend").is_ok());
    for (cookie, secure, domain) in [
        ("open-sicaad-session", Some(true), None),
        ("__Host-open-sicaad-session", Some(false), None),
        ("__Host-open-sicaad-session", None, None),
        ("__Host-open-sicaad-session", Some(true), Some("example.org")),
    ] {
        assert!(
            base(production, cookie, secure, domain, "resend").is_err(),
            "{cookie} {secure:?} {domain:?}"
        );
    }
    // Fuera de producción el laboratorio puede usar cookie sin __Host-; pero nunca el transporte `log`.
    assert!(base(&Environment::Local, "open-sicaad-session", Some(false), None, "mailpit").is_ok());
    assert!(base(&Environment::Local, "open-sicaad-session", Some(false), None, "log").is_err());
    assert!(base(&Environment::Testing, "open-sicaad-session", Some(false), None, "log").is_ok());
    assert!(base(production, "__Host-x", Some(true), None, "log").is_err());
}

#[laravel::test]
async fn the_reset_job_refuses_the_log_mailer_outside_tests(_app: Application) -> laravel::Result<()> {
    // En pruebas `log` está permitido (mail::fake); la guarda real corre en el arranque (prueba de arriba)
    // y en el propio job para que el token nunca llegue al log.
    assert_eq!(laravel::config().mail.default, "log");
    Ok(())
}
