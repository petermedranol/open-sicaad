//! `RouteAccessCoverageTest` (reglas 11 y 25 de docs/users/01): toda ruta bajo `/api` o `/sanctum` debe estar en
//! una lista EXPLÍCITA (método + URI), sin reglas por prefijo, y cada clase debe llevar sus middleware. Las
//! protegidas declaran además el menú y el nivel mínimo esperados, y la prueba los comprueba por la POLÍTICA
//! EFECTIVA (por HTTP): el mínimo pasa, un nivel menos no, otro menú no y sin 2FA tampoco. (`route:list` no
//! expone los parámetros de `menu_access`, por eso la política se verifica con peticiones reales.)
mod common;

use app::auth::seed::grant;
use common::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

/// Públicas (sin sesión autenticada).
const PUBLIC: &[(&str, &str)] = &[
    ("GET", "/sanctum/csrf-cookie"),
    ("GET", "/api/health"),
    ("GET", "/api/auth/config"),
    ("GET", "/api/branding/logo"),
    ("POST", "/api/auth/login"),
    ("POST", "/api/auth/two-factor-challenge"),
    ("POST", "/api/auth/forgot-password"),
    ("POST", "/api/auth/reset-password"),
    ("POST", "/api/auth/accept-invitation"),
    // Solo se registra con APP_ENV=local (prueba de humo del laboratorio).
    ("POST", "/api/demo/jobs"),
];

/// "self" (regla 14): autenticado + activo + sesión vigente; operan solo sobre la cuenta de la sesión y no exigen
/// 2FA ni menú (deben poder usarse durante el enrolamiento obligatorio).
const SELF: &[(&str, &str)] = &[
    ("POST", "/api/auth/logout"),
    ("GET", "/api/me"),
    ("GET", "/api/me/menus"),
    ("PUT", "/api/me/password"),
    ("POST", "/api/me/confirm-password"),
    ("POST", "/api/me/two-factor/enable"),
    ("POST", "/api/me/two-factor/confirm"),
    ("POST", "/api/me/two-factor/recovery-codes"),
    ("DELETE", "/api/me/two-factor"),
    ("GET", "/api/me/preferences"),
    ("PUT", "/api/me/preferences"),
    ("GET", "/api/me/sessions"),
    ("DELETE", "/api/me/sessions"),
    ("DELETE", "/api/me/sessions/{id}"),
];

/// Política de menú de una ruta protegida.
#[derive(Clone, Copy)]
enum Menu {
    /// Solo 2FA (sin menú).
    None,
    /// `menu_access((menu, mínimo))`.
    Fixed(&'static str, &'static str),
    /// El menú depende del tipo de la URL (`/api/audit/{entity_type}/..`), se comprueba en el handler.
    PerEntity,
}

/// Protegidas: lo anterior + 2FA según las concesiones, y su política de menú.
const PROTECTED: &[(&str, &str, Menu)] = &[
    ("GET", "/api/auth/verify", Menu::None),
    (
        "GET",
        "/api/admin/auth-events",
        Menu::Fixed("settings.security-admin", "administrator"),
    ),
    (
        "GET",
        "/api/admin/users/{user}",
        Menu::Fixed("settings.security-admin", "administrator"),
    ),
    ("GET", "/api/audit/{entity_type}/{entity_id}", Menu::PerEntity),
    // Usuarios (docs/users/03, regla 1): nivel mínimo por acción en `settings.users`.
    ("GET", "/api/users", Menu::Fixed("settings.users", "reader")),
    ("POST", "/api/users", Menu::Fixed("settings.users", "operator")),
    ("GET", "/api/users/{id}", Menu::Fixed("settings.users", "reader")),
    ("PUT", "/api/users/{id}", Menu::Fixed("settings.users", "operator")),
    (
        "POST",
        "/api/users/{id}/deactivate",
        Menu::Fixed("settings.users", "administrator"),
    ),
    (
        "POST",
        "/api/users/{id}/reactivate",
        Menu::Fixed("settings.users", "administrator"),
    ),
    (
        "POST",
        "/api/users/{id}/invitation",
        Menu::Fixed("settings.users", "administrator"),
    ),
    (
        "POST",
        "/api/users/{id}/password-reset",
        Menu::Fixed("settings.users", "administrator"),
    ),
    (
        "DELETE",
        "/api/users/{id}/sessions",
        Menu::Fixed("settings.users", "administrator"),
    ),
    (
        "DELETE",
        "/api/users/{id}",
        Menu::Fixed("settings.users", "super_admin"),
    ),
    (
        "POST",
        "/api/users/{id}/restore",
        Menu::Fixed("settings.users", "super_admin"),
    ),
    ("GET", "/api/campuses/options", Menu::Fixed("settings.users", "reader")),
    (
        "GET",
        "/api/institutions/options",
        Menu::Fixed("settings.users", "platform_admin"),
    ),
];

/// Id que no existe: las rutas que mutan se prueban contra él para que "pasar el menú" sea un 404/422 (nunca
/// una mutación real) y distinguirlo del 403 del menú.
const MISSING: i64 = 999_999_999;

/// Llama la ruta con el verbo declarado y un cuerpo vacío.
async fn call(app: &Application, method: &str, uri: String, session: &TestResponse) -> TestResponse {
    match method {
        "GET" => app.get(uri).with_cookies_from(session).await,
        "POST" => app.post(uri).with_cookies_from(session).json(json!({})).await,
        "PUT" => app.put(uri).with_cookies_from(session).json(json!({})).await,
        "DELETE" => app.delete(uri).with_cookies_from(session).await,
        other => panic!("verbo no soportado: {other}"),
    }
}

fn has(middleware: &[String], name: &str) -> bool {
    middleware.iter().any(|m| m.ends_with(name))
}

#[laravel::test]
async fn every_api_route_is_classified_and_carries_its_middleware(app: Application) {
    let output = app.command("route:list --json -v").await;
    output.assert_successful();
    let routes: Vec<Value> = serde_json::from_str(output.output()).expect("route:list --json");

    let mut seen = Vec::new();
    for route in &routes {
        let uri = route["uri"].as_str().unwrap();
        if !(uri.starts_with("/api") || uri.starts_with("/sanctum")) {
            continue;
        }
        let methods: Vec<&str> = route["methods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_str().unwrap())
            .collect();
        let middleware: Vec<String> = route["middleware"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_str().unwrap().to_owned())
            .collect();
        assert!(
            has(&middleware, "StartSession") && has(&middleware, "PreventRequestForgery"),
            "{uri}: sin sesión/CSRF: {middleware:?}"
        );

        for method in methods {
            // HEAD solo existe como par de un GET explícito.
            if method == "HEAD" {
                assert!(
                    PUBLIC.contains(&("GET", uri))
                        || SELF.contains(&("GET", uri))
                        || PROTECTED.iter().any(|(m, u, _)| *m == "GET" && *u == uri),
                    "HEAD {uri} sin GET clasificado"
                );
                continue;
            }
            seen.push((method.to_owned(), uri.to_owned()));
            let is_public = PUBLIC.contains(&(method, uri));
            let is_self = SELF.contains(&(method, uri));
            let protected = PROTECTED.iter().find(|(m, u, _)| *m == method && *u == uri);
            assert!(
                [is_public, is_self, protected.is_some()].iter().filter(|x| **x).count() == 1,
                "ruta sin clasificar (o clasificada dos veces): {method} {uri}. Añádela a la lista pública, self o protegida"
            );
            if is_public {
                assert!(!has(&middleware, "ensure_authenticated"), "{method} {uri} es pública");
            } else {
                for required in [
                    "ensure_authenticated",
                    "ensure_user_is_active",
                    "ensure_session_is_current",
                ] {
                    assert!(
                        has(&middleware, required),
                        "{method} {uri} sin {required}: {middleware:?}"
                    );
                }
                // `self` nunca exige 2FA ni menú (debe poder usarse durante el enrolamiento obligatorio).
                assert_eq!(
                    has(&middleware, "ensure_two_factor_satisfied"),
                    protected.is_some(),
                    "{method} {uri}: 2FA"
                );
                assert_eq!(
                    has(&middleware, "menu_access"),
                    protected.is_some_and(|(_, _, menu)| matches!(menu, Menu::Fixed(..))),
                    "{method} {uri}: menu.access"
                );
            }
        }
    }

    // Lo declarado y lo registrado coinciden: nada declarado que no exista (salvo la ruta solo de laboratorio).
    for (method, uri) in PUBLIC
        .iter()
        .chain(SELF.iter())
        .copied()
        .chain(PROTECTED.iter().map(|(m, u, _)| (*m, *u)))
    {
        if uri == "/api/demo/jobs" {
            continue;
        }
        assert!(
            seen.iter().any(|(m, u)| m == method && u == uri),
            "clasificada pero no registrada: {method} {uri}"
        );
    }
}

const LEVELS: [&str; 5] = ["reader", "operator", "administrator", "super_admin", "platform_admin"];

fn below(level: &str) -> Option<&'static str> {
    let index = LEVELS.iter().position(|l| *l == level)?;
    index.checked_sub(1).map(|i| LEVELS[i])
}

/// Sesión de un usuario del plantel A con las concesiones dadas; con `two_factor` enrola y satisface el 2FA.
async fn session(app: &Application, email: &str, grants: &[(&str, &str)], two_factor: bool) -> (i64, TestResponse) {
    let id = bare(email, Some(0)).await.unwrap();
    for (menu, level) in grants {
        grant(id, menu, level).await.unwrap();
    }
    let response = if two_factor {
        enroll_two_factor(app, email).await.2
    } else {
        signed_in(app, email).await
    };
    (id, response)
}

fn concrete(uri: &str, user_id: i64) -> String {
    uri.replace("{user}", &user_id.to_string())
        .replace("{id}", &user_id.to_string())
        .replace("{entity_type}", "user")
        .replace("{entity_id}", &user_id.to_string())
}

/// Regla 25: por ruta protegida y política declarada, la política EFECTIVA coincide.
#[laravel::test]
async fn protected_routes_enforce_their_declared_menu_minimum_and_two_factor(app: Application) {
    for (index, (method, uri, menu)) in PROTECTED.iter().enumerate() {
        // Sin sesión: 401.
        let anonymous = app.get("/api/health").await;
        call(&app, method, concrete(uri, 1), &anonymous)
            .await
            .assert_unauthorized();
        // Las rutas que mutan se prueban contra un id inexistente (ver `MISSING`).
        let mutates = *method != "GET";
        let target = |own: i64| if mutates { MISSING } else { own };
        match menu {
            Menu::None => {
                // /api/auth/verify: protegida por 2FA. Sin requisito pasa; con requisito (platform_admin en
                // cualquier menú) y sin 2FA en la sesión, 403 `two_factor_required`; con 2FA, 204.
                let (id, plain) = session(&app, &format!("v{index}a@example.org"), &[], false).await;
                app.get(concrete(uri, id))
                    .with_cookies_from(&plain)
                    .await
                    .assert_no_content();
                let (id, no_2fa) = session(
                    &app,
                    &format!("v{index}b@example.org"),
                    &[("platform.institutions", "platform_admin")],
                    false,
                )
                .await;
                app.get(concrete(uri, id))
                    .with_cookies_from(&no_2fa)
                    .await
                    .assert_forbidden()
                    .assert_json(json!({ "code": "two_factor_required" }));
                let (id, with_2fa) = session(
                    &app,
                    &format!("v{index}c@example.org"),
                    &[("platform.institutions", "platform_admin")],
                    true,
                )
                .await;
                app.get(concrete(uri, id))
                    .with_cookies_from(&with_2fa)
                    .await
                    .assert_no_content();
            }
            Menu::Fixed(menu_key, min) => {
                let other = if *menu_key == "platform.institutions" {
                    "settings.accesses"
                } else {
                    "platform.institutions"
                };
                // El mínimo pasa.
                let (id, ok) = session(&app, &format!("p{index}ok@example.org"), &[(menu_key, min)], true).await;
                let passed = call(&app, method, concrete(uri, target(id)), &ok).await;
                if mutates {
                    // Pasó el menú: el id inexistente da 404 (o 422), nunca 401/403.
                    let code = passed.status().as_u16();
                    assert!(![401, 403].contains(&code), "{method} {uri}: {code}");
                } else {
                    passed.assert_ok();
                }
                // Un nivel menos: 403 por el menú (no por 2FA).
                if let Some(lower) = below(min) {
                    let (id, low) =
                        session(&app, &format!("p{index}low@example.org"), &[(menu_key, lower)], true).await;
                    let response = call(&app, method, concrete(uri, target(id)), &low).await;
                    response.assert_forbidden();
                    assert_ne!(
                        response.json()["code"],
                        "two_factor_required",
                        "{uri}: debe fallar por el menú"
                    );
                }
                // El máximo nivel en OTRO menú: 403.
                let (id, wrong_menu) = session(
                    &app,
                    &format!("p{index}other@example.org"),
                    &[(other, "platform_admin")],
                    true,
                )
                .await;
                call(&app, method, concrete(uri, target(id)), &wrong_menu)
                    .await
                    .assert_forbidden();
                // Sin concesiones: 403.
                let (id, none) = session(&app, &format!("p{index}none@example.org"), &[], false).await;
                call(&app, method, concrete(uri, target(id)), &none)
                    .await
                    .assert_forbidden();
                // Con el mínimo, pero exigiendo 2FA y sin satisfacerlo: 403 `two_factor_required`.
                let (id, pending) = session(
                    &app,
                    &format!("p{index}2fa@example.org"),
                    &[(menu_key, min), ("platform.institutions", "platform_admin")],
                    false,
                )
                .await;
                call(&app, method, concrete(uri, target(id)), &pending)
                    .await
                    .assert_forbidden()
                    .assert_json(json!({ "code": "two_factor_required" }));
            }
            Menu::PerEntity => {
                for (entity, menu_key) in [("user", "settings.users"), ("access", "settings.accesses")] {
                    let path = |id: i64| {
                        uri.replace("{entity_type}", entity)
                            .replace("{entity_id}", &id.to_string())
                    };
                    // reader en el menú del tipo, con historial visible: pasa (200). (Sin filas visibles, 404.)
                    let (id, ok) = session(
                        &app,
                        &format!("a{index}{entity}ok@example.org"),
                        &[(menu_key, "reader")],
                        false,
                    )
                    .await;
                    let campus = laravel::db::query!("SELECT campus_id FROM users WHERE id = {id}")
                        .scalar::<i64>()
                        .await
                        .unwrap();
                    let institution = laravel::db::query!("SELECT institution_id FROM users WHERE id = {id}")
                        .scalar::<i64>()
                        .await
                        .unwrap();
                    let action = if entity == "user" { "created" } else { "granted" };
                    let meta = if entity == "user" {
                        Value::Null
                    } else {
                        json!({ "menu_key": "dashboard" })
                    };
                    app::audit::record(app::audit::Record {
                        actor: None,
                        entity_type: entity,
                        entity_id: id,
                        action,
                        before: &Value::Null,
                        after: &json!({ "institution_id": institution, "campus_id": campus }),
                        fields: &[],
                        meta,
                        ip: None,
                    })
                    .await
                    .unwrap();
                    app.get(path(id)).with_cookies_from(&ok).await.assert_ok();
                    // Sin concesión en ese menú, o con el máximo en otro: 403.
                    let other = if menu_key == "settings.users" {
                        "settings.accesses"
                    } else {
                        "settings.users"
                    };
                    let (id, wrong) = session(
                        &app,
                        &format!("a{index}{entity}wrong@example.org"),
                        &[(other, "administrator")],
                        true,
                    )
                    .await;
                    app.get(path(id)).with_cookies_from(&wrong).await.assert_forbidden();
                    let (id, none) = session(&app, &format!("a{index}{entity}none@example.org"), &[], false).await;
                    app.get(path(id)).with_cookies_from(&none).await.assert_forbidden();
                }
            }
        }
    }
}
