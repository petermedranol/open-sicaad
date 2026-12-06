use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{admin, audit_log, auth, me, system, two_factor, users};
use crate::http::middleware::{authenticated, menu_access, protected};

/// Todas las rutas van en el grupo `web` (sesión + CSRF), bajo `/api`, más la cookie CSRF.
pub fn routes(route: &mut Router) {
    // Públicas.
    route.get("/sanctum/csrf-cookie", auth::csrf_cookie);
    route.prefix("/api").group(|route| {
        route.get("/health", system::health);
        route.get("/auth/config", auth::config);
        route.get("/branding/logo", auth::logo);
        route.post("/auth/login", auth::login);
        route.post("/auth/two-factor-challenge", auth::two_factor_challenge);
        route.post("/auth/forgot-password", auth::forgot_password);
        route.post("/auth/reset-password", auth::reset_password);
        route.post("/auth/accept-invitation", users::accept_invitation);

        // Solo laboratorio: la prueba de humo encola un trabajo sin autenticarse.
        if std::env::var("APP_ENV").is_ok_and(|env| env == "local") {
            route.post("/demo/jobs", system::demo_job);
        }

        // "self": autenticado + activo + sesión vigente. Sin exigir 2FA: perfil, 2FA, logout, me.
        route.middleware(authenticated()).group(|route| {
            route.post("/auth/logout", auth::logout);
            route.get("/me", me::show);
            route.get("/me/menus", me::menus);
            route.put("/me/password", me::update_password);
            route.post("/me/confirm-password", me::confirm_password);
            route.post("/me/two-factor/enable", two_factor::enable);
            route.post("/me/two-factor/confirm", two_factor::confirm);
            route.post("/me/two-factor/recovery-codes", two_factor::recovery_codes);
            route.delete("/me/two-factor", two_factor::disable);
            route.get("/me/preferences", me::preferences_show);
            route.put("/me/preferences", me::preferences_update);
            route.get("/me/sessions", me::list_sessions);
            route.delete("/me/sessions", me::destroy_other_sessions);
            route.delete("/me/sessions/{id}", me::destroy_session);
        });

        // Protegidas: lo anterior + 2FA según las concesiones (+ acceso por menú).
        route.middleware(protected()).group(|route| {
            route.get("/auth/verify", auth::verify);
            // `settings.security-admin` (regla 14): `settings.security` queda solo con rutas self.
            route
                .get("/admin/auth-events", admin::auth_events)
                .middleware(menu_access(("settings.security-admin", "administrator")));
            route
                .get("/admin/users/{user}", admin::show_user)
                .middleware(menu_access(("settings.security-admin", "administrator")));
            // Historial genérico: el menú depende del tipo (reader como mínimo), se comprueba en el handler.
            route.get("/audit/{entity_type}/{entity_id}", audit_log::index);

            // Usuarios (docs/users/03): nivel mínimo por acción sobre `settings.users` (regla 1); alcance y
            // jerarquía se revalidan en cada acción.
            route
                .get("/users", users::index)
                .middleware(menu_access(("settings.users", "reader")));
            route
                .post("/users", users::store)
                .middleware(menu_access(("settings.users", "operator")));
            route
                .get("/users/{id}", users::show)
                .middleware(menu_access(("settings.users", "reader")));
            route
                .put("/users/{id}", users::update)
                .middleware(menu_access(("settings.users", "operator")));
            route
                .post("/users/{id}/deactivate", users::deactivate)
                .middleware(menu_access(("settings.users", "administrator")));
            route
                .post("/users/{id}/reactivate", users::reactivate)
                .middleware(menu_access(("settings.users", "administrator")));
            route
                .post("/users/{id}/invitation", users::resend_invitation)
                .middleware(menu_access(("settings.users", "administrator")));
            route
                .post("/users/{id}/password-reset", users::password_reset)
                .middleware(menu_access(("settings.users", "administrator")));
            route
                .delete("/users/{id}/sessions", users::revoke_sessions)
                .middleware(menu_access(("settings.users", "administrator")));
            route
                .delete("/users/{id}", users::destroy)
                .middleware(menu_access(("settings.users", "super_admin")));
            route
                .post("/users/{id}/restore", users::restore)
                .middleware(menu_access(("settings.users", "super_admin")));
            route
                .get("/campuses/options", users::campuses)
                .middleware(menu_access(("settings.users", "reader")));
            route
                .get("/institutions/options", users::institutions)
                .middleware(menu_access(("settings.users", "platform_admin")));
        });
    });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
