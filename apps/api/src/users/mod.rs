//! Dominio de usuarios (docs/users/03): REFERENCIA de todo CRUD de Open SICAAD.
//!
//! Estructura (cada pieza, un solo lugar):
//! - `input`: validación de los cuerpos (nombre, correo, plantel) -> `Errors`.
//! - `view`: lectura de un usuario (`UserRecord`) y su JSON (`UserRow`); la lista reutiliza el mismo `SELECT`.
//! - `can`: el ÚNICO sitio donde se calcula `can` (qué puede hacer el actor sobre el registro).
//! - `commands`: una función por acción de escritura, cada una en UNA transacción con las filas bloqueadas
//!   y el actor/alcance/jerarquía revalidados (`accounts::prepare`), más auditoría en la misma transacción.
//! - `invitation`: tokens de invitación y aceptación pública.
//!
//! Los handlers (`http/handlers/users/`) solo traducen HTTP <-> estas funciones.

pub mod can;
pub mod commands;
pub mod input;
pub mod invitation;
pub mod view;

use crate::auth::accounts::Outcome;

/// Menú que protege todas las rutas de usuarios.
pub const MENU: &str = "settings.users";

/// Errores de validación por campo: `(campo, mensaje)`.
pub type Errors = Vec<(String, String)>;

/// Por qué una acción no se realizó (los handlers lo traducen a HTTP en un solo lugar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Alcance, jerarquía, auto-daño, última administración efectiva, bloqueo ocupado.
    Access(Outcome),
    /// 422 con errores por campo.
    Invalid(Errors),
    /// 409 con su `code`.
    Conflict(&'static str),
}

impl Failure {
    pub fn invalid(field: &str, message: &str) -> Self {
        Failure::Invalid(vec![(field.to_owned(), message.to_owned())])
    }
}
