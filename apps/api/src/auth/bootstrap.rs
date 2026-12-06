//! Arranque del sistema (regla 20): el PRIMER platform_admin, y la primera institución si falta, se crean de
//! forma atómica (transacción + bloqueo consultivo). Solo funciona si no existe ningún platform_admin; los
//! demás solo desde la UI. Un fallo a mitad no deja nada a medias: reintentar es seguro.

use laravel::db;
use laravel::hash;
use serde_json::json;

use super::crypto::normalize_email;
use super::seed;
use super::throttle::{now_secs, ts};
use crate::audit::{self, Record};

/// Clave del bloqueo consultivo del arranque (distinta de `accounts::ADMIN_LOCK`).
pub const BOOTSTRAP_LOCK: i64 = 0x5349_4341_4144_0002;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bootstrap {
    Created {
        institution_id: i64,
        user_id: i64,
        password: String,
    },
    /// Ya existe algún platform_admin: no se hace nada.
    AlreadyExists,
    /// El correo ya pertenece a otro usuario.
    EmailTaken,
}

/// Punto de fallo inyectable en pruebas para comprobar que el arranque es atómico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailAt {
    AfterInstitution,
    AfterUser,
}

pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        };
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-').to_owned();
    if slug.is_empty() {
        "institucion".to_owned()
    } else {
        slug.chars().take(100).collect()
    }
}

pub async fn create_first_platform_admin(
    email: &str,
    name: &str,
    institution: Option<&str>,
) -> laravel::Result<Bootstrap> {
    create_first_platform_admin_with(email, name, institution, None).await
}

/// Igual que la anterior, con un fallo inyectable (solo pruebas).
pub async fn create_first_platform_admin_with(
    email: &str,
    name: &str,
    institution: Option<&str>,
    fail_at: Option<FailAt>,
) -> laravel::Result<Bootstrap> {
    let email = normalize_email(email);
    let password = seed::generate_password();
    // bcrypt es caro: antes de abrir la transacción y tomar el bloqueo.
    let hashed = hash::make(&password).await?;
    db::transaction(async |_| -> laravel::Result<Bootstrap> {
        let (lock, statement) = (
            crate::config::auth_security().lock_timeout_ms.to_string(),
            crate::config::auth_security().statement_timeout_ms.to_string(),
        );
        db::query!("SELECT set_config('lock_timeout', {lock}, true)").select_one().await?;
        db::query!("SELECT set_config('statement_timeout', {statement}, true)").select_one().await?;
        db::query!("SELECT pg_advisory_xact_lock({BOOTSTRAP_LOCK})").select_one().await?;
        let exists = db::query!(
            "SELECT 1 FROM menu_user_access mua JOIN access_levels al ON al.id = mua.access_level_id \
             WHERE al.key = 'platform_admin' LIMIT 1"
        )
        .select_one()
        .await?
        .is_some();
        if exists {
            return Ok(Bootstrap::AlreadyExists);
        }
        if db::query!("SELECT 1 FROM users WHERE lower(email) = {email}").select_one().await?.is_some() {
            return Ok(Bootstrap::EmailTaken);
        }

        let institution_id = match institution.map(str::trim).filter(|text| !text.is_empty()) {
            Some(text) => {
                let slug = slugify(text);
                match db::query!("SELECT id FROM institutions WHERE slug = {slug} OR lower(name) = lower({text})")
                    .scalar::<i64>()
                    .await?
                {
                    Some(id) => id,
                    None => insert_institution(text, &slug).await?,
                }
            }
            None => match db::query!("SELECT min(id) FROM institutions").scalar::<i64>().await? {
                Some(id) => id,
                None => insert_institution("Institución principal", "principal").await?,
            },
        };
        if fail_at == Some(FailAt::AfterInstitution) {
            return Err(laravel::abort_with(500, "fallo inyectado tras crear la institución"));
        }

        let now = ts(now_secs());
        let user_id = db::query!(
            "INSERT INTO users (institution_id, name, email, password, password_changed_at, created_at, updated_at) \
             VALUES ({institution_id}, {name}, {email}, {hashed}, {now}, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await?
        .unwrap_or_default();
        if fail_at == Some(FailAt::AfterUser) {
            return Err(laravel::abort_with(500, "fallo inyectado tras crear el usuario"));
        }
        seed::grant_all(user_id, "platform_admin").await?;
        let after = json!({ "name": name, "email": email, "institution_id": institution_id, "campus_id": null, "is_active": true });
        audit::record(Record {
            actor: None,
            entity_type: "user",
            entity_id: user_id,
            action: "created",
            before: &serde_json::Value::Null,
            after: &after,
            fields: &["name", "email", "institution_id", "is_active"],
            meta: serde_json::Value::Null,
            ip: None,
        })
        .await?;
        Ok(Bootstrap::Created { institution_id, user_id, password: password.clone() })
    })
    .await
}

async fn insert_institution(name: &str, slug: &str) -> laravel::Result<i64> {
    let short: String = name.chars().take(60).collect();
    Ok(
        db::query!("INSERT INTO institutions (name, short_name, slug) VALUES ({name}, {short}, {slug}) RETURNING id")
            .insert_returning_id()
            .await?
            .unwrap_or_default(),
    )
}
