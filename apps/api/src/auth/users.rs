//! Usuarios autenticables: consultas SQL y proveedor del guard de sesión.

use laravel::auth::{Authenticatable, UserProvider};
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::time::Timestamp;

#[derive(Clone, db::FromRow)]
pub struct AuthUser {
    pub id: i64,
    pub institution_id: i64,
    pub campus_id: Option<i64>,
    pub name: String,
    pub email: String,
    /// `None` = usuario invitado que aún no define su contraseña.
    pub password: Option<PasswordHash>,
    pub is_active: bool,
    pub auth_version: i32,
    pub two_factor_secret: Option<String>,
    pub two_factor_confirmed_at: Option<Timestamp>,
    pub two_factor_last_step: Option<i64>,
}

impl std::fmt::Debug for AuthUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthUser").field("id", &self.id).finish_non_exhaustive()
    }
}

impl Authenticatable for AuthUser {
    type Id = i64;

    fn auth_id(&self) -> i64 {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        self.password.as_ref()
    }

    // Sin "Recordarme" (D15).
    fn remember_token(&self) -> Option<&str> {
        None
    }
}

impl AuthUser {
    pub fn two_factor_enabled(&self) -> bool {
        self.two_factor_confirmed_at.is_some() && self.two_factor_secret.is_some()
    }

    /// ¿Coincide la contraseña? Sin contraseña definida (invitado) nunca coincide.
    pub async fn check_password(&self, candidate: &str) -> bool {
        match &self.password {
            Some(hash) => laravel::hash::check(candidate, hash).await,
            None => false,
        }
    }
}

/// Usuario por id, esté activo o no (no borrado).
pub async fn find(id: i64) -> laravel::Result<Option<AuthUser>> {
    db::query!(
        "SELECT u.id, u.institution_id, u.campus_id, u.name, u.email, u.password, u.is_active, \
        u.auth_version, u.two_factor_secret, u.two_factor_confirmed_at, u.two_factor_last_step \
        FROM users u \
        WHERE u.id = {id} AND u.deleted_at IS NULL"
    )
    .select_one_as()
    .await
}

/// Usuario por correo normalizado (no borrado), esté activo o no.
pub async fn find_by_email(email: &str) -> laravel::Result<Option<AuthUser>> {
    db::query!(
        "SELECT u.id, u.institution_id, u.campus_id, u.name, u.email, u.password, u.is_active, \
        u.auth_version, u.two_factor_secret, u.two_factor_confirmed_at, u.two_factor_last_step \
        FROM users u \
        WHERE lower(u.email) = {email} AND u.deleted_at IS NULL"
    )
    .select_one_as()
    .await
}

/// Incrementa `auth_version` y devuelve la nueva (spec 01 §auth_version).
pub async fn bump_auth_version(user_id: i64) -> laravel::Result<i32> {
    let now = laravel::now().timestamp();
    Ok(db::query!("UPDATE users SET auth_version = auth_version + 1, updated_at = {now} WHERE id = {user_id} RETURNING auth_version")
        .scalar::<i32>()
        .await?
        .unwrap_or(1))
}

/// Proveedor del guard: solo resuelve usuarios activos y no borrados, así que un usuario
/// desactivado deja de estar autenticado en la siguiente petición.
pub struct AuthUsers;

impl UserProvider for AuthUsers {
    type User = AuthUser;

    async fn find(&self, id: &i64) -> laravel::Result<Option<AuthUser>> {
        Ok(find(*id).await?.filter(|user| user.is_active))
    }

    async fn find_for_login(&self, login: &str) -> laravel::Result<Option<AuthUser>> {
        let email = super::crypto::normalize_email(login);
        Ok(find_by_email(&email).await?.filter(|user| user.is_active))
    }

    async fn update_password(&self, user: &AuthUser, password: &PasswordHash) -> laravel::Result<()> {
        let (id, now) = (user.id, laravel::now().timestamp());
        db::query!(
            "UPDATE users SET password = {password}, password_changed_at = {now}, updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await?;
        Ok(())
    }

    async fn update_remember_token(&self, _user: &AuthUser, _token: &str) -> laravel::Result<()> {
        Ok(())
    }
}

/// Usuario con la fila bloqueada (`FOR UPDATE`); úsese dentro de `db::transaction`.
pub async fn lock(id: i64) -> laravel::Result<Option<AuthUser>> {
    db::query!(
        "SELECT u.id, u.institution_id, u.campus_id, u.name, u.email, u.password, u.is_active, \
        u.auth_version, u.two_factor_secret, u.two_factor_confirmed_at, u.two_factor_last_step \
        FROM users u \
        WHERE u.id = {id} AND u.deleted_at IS NULL FOR UPDATE OF u"
    )
    .select_one_as()
    .await
}

/// Usuario ELIMINADO con la fila bloqueada (para restaurarlo).
pub async fn lock_deleted(id: i64) -> laravel::Result<Option<AuthUser>> {
    db::query!(
        "SELECT u.id, u.institution_id, u.campus_id, u.name, u.email, u.password, u.is_active, \
        u.auth_version, u.two_factor_secret, u.two_factor_confirmed_at, u.two_factor_last_step \
        FROM users u \
        WHERE u.id = {id} AND u.deleted_at IS NOT NULL FOR UPDATE OF u"
    )
    .select_one_as()
    .await
}

/// Fila bloqueada que sigue siendo la que se validó fuera de la transacción: activa, misma versión de
/// credenciales y mismo hash. `None` = quedó obsoleta (reset, cambio o desactivación concurrentes).
pub async fn lock_current(snapshot: &AuthUser, same_password: bool) -> laravel::Result<Option<AuthUser>> {
    Ok(lock(snapshot.id).await?.filter(|locked| {
        locked.is_active
            && locked.auth_version == snapshot.auth_version
            && (!same_password
                || locked.password.as_ref().map(PasswordHash::as_str)
                    == snapshot.password.as_ref().map(PasswordHash::as_str))
    }))
}

/// Desactiva al usuario sin jerarquía ni alcance (uso interno y de pruebas; el CRUD usa
/// `accounts::set_active`). Sí protege a la última administración efectiva (regla 19): `Err` 409 si la deja
/// vacía. El trigger `users_guard_activation` (migración 000006) hace lo demás para TODA
/// desactivación, también un UPDATE directo: incrementa `auth_version`, borra sesiones y desafíos y audita.
pub async fn deactivate(user_id: i64, actor_id: Option<i64>) -> laravel::Result<()> {
    db::transaction(async |_| {
        super::accounts::begin_guarded().await?;
        if super::accounts::would_empty_admins(Some(user_id), None).await? {
            return Err(laravel::abort_with(
                409,
                "dejaría al sistema sin administración efectiva",
            ));
        }
        if let Some(actor) = actor_id {
            let actor = actor.to_string();
            db::query!("SELECT set_config('app.actor_id', {actor}, true)")
                .select_one()
                .await?;
        }
        let now = laravel::now().timestamp();
        db::query!("UPDATE users SET is_active = false, updated_at = {now} WHERE id = {user_id}")
            .update()
            .await?;
        Ok(())
    })
    .await
}
