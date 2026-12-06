//! Comprobaciones de arranque (fail-fast): la API se niega a arrancar con una configuración insegura.

use laravel::config::app::Environment;

/// Datos de configuración relevantes para el arranque.
pub struct Deployment<'a> {
    pub env: &'a Environment,
    pub cookie: &'a str,
    pub secure: Option<bool>,
    pub path: &'a str,
    pub domain: Option<&'a str>,
    pub mailer: &'a str,
}

/// En producción la cookie de sesión debe ser `__Host-…`, `Secure`, `Path=/` y sin `Domain` (spec 01 #3).
/// Fuera de pruebas, el correo no puede ir por el transporte `log`, que escribiría los enlaces de reset.
pub fn check(deployment: &Deployment<'_>) -> Result<(), String> {
    if *deployment.env == Environment::Production {
        let mut problems = Vec::new();
        if !deployment.cookie.starts_with("__Host-") {
            problems.push("SESSION_COOKIE debe empezar con `__Host-`");
        }
        if deployment.secure != Some(true) {
            problems.push("SESSION_SECURE_COOKIE debe ser true");
        }
        if deployment.path != "/" {
            problems.push("la cookie de sesión debe tener Path=/");
        }
        if deployment.domain.is_some_and(|domain| !domain.is_empty()) {
            problems.push("la cookie de sesión no debe fijar Domain");
        }
        if !problems.is_empty() {
            return Err(format!(
                "configuración insegura para APP_ENV=production: {}",
                problems.join("; ")
            ));
        }
    }
    if *deployment.env != Environment::Testing && deployment.mailer == "log" {
        return Err(
            "MAIL_MAILER=log escribiría los enlaces de restablecimiento en el log: configura un transporte de entrega"
                .to_owned(),
        );
    }
    Ok(())
}

/// Comprueba la configuración efectiva de la aplicación en curso.
pub fn check_current() -> laravel::Result<()> {
    let config = laravel::config();
    let session = &config.session;
    check(&Deployment {
        env: &config.app.env,
        cookie: &session.cookie,
        secure: session.secure,
        path: &session.path,
        domain: session.domain.as_deref(),
        mailer: &config.mail.default,
    })
    .map_err(|message| laravel::abort_with(500, message))
}

/// ¿Se está ejecutando un comando de migración o de preparación? Esos no sirven peticiones y deben poder correr
/// sobre una base sin migrar (si no, `migrate` no podría ejecutarse nunca).
fn is_migration_command() -> bool {
    std::env::args().nth(1).is_some_and(|command| {
        command.starts_with("migrate") || command.starts_with("db:") || command.starts_with("make:")
    })
}

/// Regla 17: `TWO_FACTOR_REQUIRED` se valida al arrancar (formato, niveles y menús existentes) contra el catálogo
/// PERSISTIDO. Si no se puede consultar el catálogo (base caída, sin migrar) o la regla no encaja, la API no arranca:
/// no sirve peticiones con una regla sin validar. Excepciones: comandos de migración y el entorno de pruebas con una
/// base aún vacía (las pruebas crean y migran sus propias bases).
pub async fn check_two_factor_rules() -> laravel::Result<()> {
    let raw = crate::config::auth_security().two_factor_required;
    let catalog = laravel::db::query!(
        "SELECT 1 FROM information_schema.columns WHERE table_name = 'menus' AND column_name = 'is_self'"
    )
    .select_one()
    .await
    .map(|row| row.is_some());
    let menus = match catalog {
        Ok(true) => laravel::db::query!("SELECT key FROM menus")
            .select_as::<String>()
            .await
            .map(Some)
            .map_err(|error| error.to_string()),
        Ok(false) => Ok(None),
        Err(error) => Err(error.to_string()),
    };
    let lenient = is_migration_command() || laravel::config().app.env == laravel::config::app::Environment::Testing;
    validate_against_catalog(&raw, menus, lenient).map_err(|message| laravel::abort_with(500, message))
}

/// Decisión pura de `check_two_factor_rules`: `menus` es el resultado de leer el catálogo (`Ok(None)` = base sin el
/// modelo de acceso migrado). Solo en modo tolerante (comandos de migración, pruebas) se acepta no poder leerlo.
pub fn validate_against_catalog(
    raw: &str,
    menus: Result<Option<Vec<String>>, String>,
    lenient: bool,
) -> Result<(), String> {
    match menus {
        Ok(Some(menus)) => check_two_factor_rules_with(raw, Some(&menus)),
        Ok(None) | Err(_) if lenient => check_two_factor_rules_with(raw, None),
        Ok(None) => Err(
            "TWO_FACTOR_REQUIRED no se puede validar: la base no tiene el catálogo de menús (¿falta migrar?)"
                .to_owned(),
        ),
        Err(error) => Err(format!(
            "TWO_FACTOR_REQUIRED no se puede validar: error al leer el catálogo ({error})"
        )),
    }
}

/// Parte pura de la validación (los menús son opcionales: `None` = no comprobar su existencia).
pub fn check_two_factor_rules_with(raw: &str, menus: Option<&[String]>) -> Result<(), String> {
    let levels: Vec<&str> = crate::auth::seed::LEVELS.iter().map(|(key, _)| *key).collect();
    crate::auth::access::validate_two_factor_rules(raw, &levels, menus)
        .map_err(|problem| format!("TWO_FACTOR_REQUIRED inválido: {problem}"))
}
