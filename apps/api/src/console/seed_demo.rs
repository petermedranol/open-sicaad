use laravel::config::app::Environment;
use laravel::console::{Console, command};
use laravel::db;

use crate::auth::accounts;
use crate::auth::seed::{self, NewUser};

/// Datos de laboratorio: institución demo, dos planteles y usuarios por nivel. Idempotente; imprime las
/// contraseñas generadas solo de los usuarios que crea.
/// `admin@` platform_admin en todos los menús; `administrator@` administrator en `settings.users` y
/// `settings.accesses` (plantel A); `reader@` reader en `settings.users` (plantel A); `reader.b@` igual (plantel B).
#[command("open-sicaad:seed-demo")]
pub async fn seed_demo(console: &mut Console) -> laravel::Result<()> {
    if !matches!(laravel::config().app.env, Environment::Local | Environment::Testing) {
        console.error("open-sicaad:seed-demo solo corre con APP_ENV=local.");
        return Err(laravel::abort_with(500, "solo para laboratorio"));
    }
    seed::reference_data().await?;
    let (institution, campus_a, campus_b) = seed::demo_institution().await?;
    // Concede accesos: transacción con el bloqueo de la administración efectiva. No crea un platform_admin
    // si ya existe alguno (los adicionales solo se crean desde la interfaz; regla 20).
    let lines = db::transaction(async |_| -> laravel::Result<Vec<(bool, String)>> {
        accounts::begin_guarded().await?;
        run(institution, campus_a, campus_b).await
    })
    .await?;
    for (is_info, line) in lines {
        if is_info {
            console.info(line);
        } else {
            console.line(line);
        }
    }
    Ok(())
}

async fn run(institution: i64, campus_a: i64, campus_b: i64) -> laravel::Result<Vec<(bool, String)>> {
    let mut out = Vec::new();
    let platform_exists = db::query!(
        "SELECT 1 FROM menu_user_access mua JOIN access_levels al ON al.id = mua.access_level_id \
         WHERE al.key = 'platform_admin' LIMIT 1"
    )
    .select_one()
    .await?
    .is_some();
    let users: [(&str, &str, &str, Option<i64>); 4] = [
        (
            "admin@example.org",
            "Administrador de plataforma",
            "platform_admin",
            None,
        ),
        (
            "administrator@example.org",
            "Administrador Demo",
            "administrator",
            Some(campus_a),
        ),
        ("reader@example.org", "Lectura Demo", "reader", Some(campus_a)),
        ("reader.b@example.org", "Lectura Plantel B", "reader", Some(campus_b)),
    ];
    for (email, name, level, campus_id) in users {
        if level == "platform_admin" && platform_exists {
            out.push((true, format!("Ya existe un platform_admin: no se crea {email}.")));
            continue;
        }
        if db::query!("SELECT id FROM users WHERE lower(email) = {email}")
            .scalar::<i64>()
            .await?
            .is_some()
        {
            out.push((true, format!("{email} ya existe.")));
            continue;
        }
        let password = seed::generate_password();
        let id = seed::create_user(NewUser {
            email,
            name,
            password: &password,
            institution_id: institution,
            campus_id,
        })
        .await?;
        match level {
            "platform_admin" => seed::grant_all(id, "platform_admin").await?,
            "administrator" => {
                seed::grant(id, "settings.users", "administrator").await?;
                seed::grant(id, "settings.accesses", "administrator").await?;
            }
            _ => seed::grant(id, "settings.users", "reader").await?,
        }
        out.push((false, format!("{email} {password}")));
    }
    Ok(out)
}
