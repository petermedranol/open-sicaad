use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Aplicación nueva para pruebas: lee `.env`/`.env.testing` y aplica los overrides de abajo.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("CACHE_STORE", "memory"),
            ("MAIL_MAILER", "log"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "database"),
            ("SESSION_COOKIE", "open-sicaad-session"),
            ("SESSION_SECURE_COOKIE", "false"),
            ("FRONTEND_URL", "http://localhost:8100"),
            ("CAPTCHA_DRIVER", "none"),
            ("AUTH_IP_ALLOWLIST", ""),
            ("AUTH_ACCOUNT_DELAY_UNIT_MS", "5"),
            ("AUTH_ACCOUNT_DELAY_CAP_MS", "20"),
            ("PASSWORD_CHECK_PWNED", "false"),
            ("BRANDING_INSTITUTION_SLUG", "demo"),
        ])
        .refresh_database()
        .seed_once(crate::seeders::database)
}
