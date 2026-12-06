pub mod auth_security;
mod cors;
mod database;

pub use auth_security::AuthSecurity;

/// La configuración de seguridad de autenticación de la aplicación en curso.
pub fn auth_security() -> AuthSecurity {
    laravel::config().section::<AuthSecurity>().clone()
}
