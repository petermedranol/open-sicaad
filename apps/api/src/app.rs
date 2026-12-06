use laravel::Application;
use laravel::config::mail::MailerConfig;
use laravel::foundation::ApplicationBuilder;

use crate::auth::AuthUsers;
use crate::config::AuthSecurity;
use crate::mail::MailpitTransport;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

/// URL de la API HTTP de Mailpit (el framework no trae transporte SMTP).
pub struct MailpitConfig {
    pub url: String,
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_config(|config, env| {
            config.set(MailpitConfig {
                url: env.get("MAILPIT_URL").unwrap_or_default(),
            });
            config.mail.add_mailer("mailpit", MailerConfig::custom("mailpit"));
        })
        .with_services(|app| {
            app.instance(AuthUsers);
            app.mail().extend("mailpit", async |app, _mailer| {
                let url = app.config().section::<MailpitConfig>().url.clone();
                Ok(MailpitTransport { url })
            });
        })
        .with_auth(|auth, _| {
            auth.session::<AuthUsers>();
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .booted(async |_| {
            crate::boot::check_current()?;
            crate::boot::check_two_factor_rules().await
        })
        .with_middleware(|middleware, config| {
            middleware.trust_proxies(config.section::<AuthSecurity>().trusted_proxies.clone());
        })
}

pub fn create() -> Application {
    configure().create()
}
