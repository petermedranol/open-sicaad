//! Datos iniciales y alta de usuarios (los usan los comandos, el seeder y las pruebas).

use laravel::db;
use laravel::hash;

use super::crypto::normalize_email;
use super::throttle::{now_secs, ts};

/// Prioridades de los niveles (regla 12). Las fija la migración; aquí solo se comprueban.
pub const LEVELS: [(&str, i32); 5] = [
    ("reader", 10),
    ("operator", 20),
    ("administrator", 30),
    ("super_admin", 40),
    ("platform_admin", 50),
];

/// Menús que declara este módulo (los crea la migración; D1).
pub const MENUS: [&str; 8] = [
    "dashboard",
    "settings",
    "settings.security",
    "settings.security-admin",
    "settings.users",
    "settings.accesses",
    "platform",
    "platform.institutions",
];

/// Ya no es fuente de datos (regla 12): solo verifica que niveles y menús sean los esperados.
pub async fn reference_data() -> laravel::Result<()> {
    for (key, priority) in LEVELS {
        let actual = db::query!("SELECT priority FROM access_levels WHERE key = {key}")
            .scalar::<i32>()
            .await?;
        if actual != Some(priority) {
            return Err(laravel::abort_with(
                500,
                format!("el nivel {key} debe tener prioridad {priority} (migración sin aplicar)"),
            ));
        }
    }
    for key in MENUS {
        if db::query!("SELECT 1 FROM menus WHERE key = {key}")
            .select_one()
            .await?
            .is_none()
        {
            return Err(laravel::abort_with(
                500,
                format!("falta el menú {key} (migración sin aplicar)"),
            ));
        }
    }
    Ok(())
}

/// Institución y dos planteles de demostración. Devuelve `(institución, plantel A, plantel B)`.
pub async fn demo_institution() -> laravel::Result<(i64, i64, i64)> {
    db::query!(
        "INSERT INTO institutions (name, short_name, slug) VALUES ('Institución Demo', 'Demo', 'demo') \
         ON CONFLICT (slug) DO NOTHING"
    )
    .update()
    .await?;
    let institution = db::query!("SELECT id FROM institutions WHERE slug = 'demo'")
        .scalar::<i64>()
        .await?
        .unwrap_or_default();
    let mut campuses = Vec::new();
    for (code, name) in [("A", "Plantel A"), ("B", "Plantel B")] {
        db::query!("INSERT INTO campuses (institution_id, code, name) VALUES ({institution}, {code}, {name}) ON CONFLICT (institution_id, code) DO NOTHING")
            .update()
            .await?;
        campuses.push(
            db::query!("SELECT id FROM campuses WHERE institution_id = {institution} AND code = {code}")
                .scalar::<i64>()
                .await?
                .unwrap_or_default(),
        );
    }
    Ok((institution, campuses[0], campuses[1]))
}

pub struct NewUser<'a> {
    pub email: &'a str,
    pub name: &'a str,
    pub password: &'a str,
    pub institution_id: i64,
    pub campus_id: Option<i64>,
}

/// Crea un usuario sin accesos (los niveles se conceden por menú con `grant`). El plantel debe pertenecer
/// a la institución (también lo exige una FK compuesta).
pub async fn create_user(new: NewUser<'_>) -> laravel::Result<i64> {
    let email = normalize_email(new.email);
    let institution = new.institution_id;
    if let Some(campus) = new.campus_id {
        let belongs = db::query!("SELECT 1 FROM campuses WHERE id = {campus} AND institution_id = {institution}")
            .select_one()
            .await?
            .is_some();
        if !belongs {
            return Err(laravel::abort_with(
                500,
                "el plantel no pertenece a la institución del usuario",
            ));
        }
    }
    let password = hash::make(new.password).await?;
    let (name, campus, now) = (new.name, new.campus_id, ts(now_secs()));
    let id = db::query!(
        "INSERT INTO users (institution_id, campus_id, name, email, password, password_changed_at, created_at, updated_at) \
         VALUES ({institution}, {campus}, {name}, {email}, {password}, {now}, {now}, {now}) RETURNING id"
    )
    .insert_returning_id()
    .await?
    .unwrap_or_default();
    Ok(id)
}

/// Da acceso a un menú con un nivel.
pub async fn grant(user_id: i64, menu_key: &str, level: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO menu_user_access (user_id, menu_id, access_level_id) \
         SELECT {user_id}, m.id, al.id FROM menus m, access_levels al WHERE m.key = {menu_key} AND al.key = {level} \
         ON CONFLICT (user_id, menu_id) DO UPDATE SET access_level_id = EXCLUDED.access_level_id"
    )
    .insert()
    .await?;
    Ok(())
}

/// Concede `level` en todos los menús (también los inactivos). Idempotente; el nivel pasa a ser exactamente `level`.
pub async fn grant_all(user_id: i64, level: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO menu_user_access (user_id, menu_id, access_level_id) \
         SELECT {user_id}, m.id, al.id FROM menus m, access_levels al WHERE al.key = {level} \
         ON CONFLICT (user_id, menu_id) DO UPDATE SET access_level_id = EXCLUDED.access_level_id"
    )
    .insert()
    .await?;
    Ok(())
}

/// Contraseña generada que cumple la política (letras y números).
pub fn generate_password() -> String {
    loop {
        let candidate = laravel::str::random(20);
        if candidate.chars().any(|c| c.is_ascii_digit()) && candidate.chars().any(|c| c.is_ascii_alphabetic()) {
            return candidate;
        }
    }
}
