//! Validación de los cuerpos de usuarios: UN solo lugar (crear y editar la comparten).

use serde_json::Value;

use super::Errors;
use crate::auth::crypto::normalize_email;

pub const NAME_MIN: usize = 2;
pub const NAME_MAX: usize = 120;
pub const EMAIL_MAX: usize = 255;

/// Cuerpo tal como llegó: `None` = ausente; `campus: Some(None)` = `campus_id: null` explícito.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Raw {
    pub name: Option<String>,
    pub email: Option<String>,
    pub campus: Option<Option<i64>>,
    pub institution: Option<i64>,
}

/// Interpreta el JSON del cuerpo (los tipos incorrectos son errores 422 por campo).
pub fn parse(bytes: Option<&[u8]>) -> Result<Raw, Errors> {
    let body: Value = match bytes.filter(|bytes| !bytes.is_empty()) {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|_| vec![body_error()])?,
        None => Value::Object(Default::default()),
    };
    let Some(object) = body.as_object() else {
        return Err(vec![body_error()]);
    };
    let mut raw = Raw::default();
    let mut errors = Errors::new();
    let mut text = |key: &str, label: &str, slot: &mut Option<String>| match object.get(key) {
        None | Some(Value::Null) => {}
        Some(Value::String(value)) => *slot = Some(value.clone()),
        Some(_) => errors.push((key.to_owned(), format!("{label} no es válido."))),
    };
    text("name", "El nombre", &mut raw.name);
    text("email", "El correo", &mut raw.email);
    match object.get("campus_id") {
        None => {}
        Some(Value::Null) => raw.campus = Some(None),
        Some(value) => match value.as_i64().filter(|id| *id >= 1) {
            Some(id) => raw.campus = Some(Some(id)),
            None => errors.push(("campus_id".to_owned(), "El plantel no es válido.".to_owned())),
        },
    }
    match object.get("institution_id") {
        None | Some(Value::Null) => {}
        Some(value) => match value.as_i64().filter(|id| *id >= 1) {
            Some(id) => raw.institution = Some(id),
            None => errors.push(("institution_id".to_owned(), "La institución no es válida.".to_owned())),
        },
    }
    if errors.is_empty() { Ok(raw) } else { Err(errors) }
}

fn body_error() -> (String, String) {
    ("body".to_owned(), "El cuerpo debe ser un objeto JSON.".to_owned())
}

/// Nombre sin espacios sobrantes, de 2 a 120 caracteres.
pub fn name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    let length = name.chars().count();
    if length < NAME_MIN {
        return Err(format!("El nombre debe tener al menos {NAME_MIN} caracteres."));
    }
    if length > NAME_MAX {
        return Err(format!("El nombre no puede pasar de {NAME_MAX} caracteres."));
    }
    Ok(name.to_owned())
}

/// Correo normalizado (trim + minúsculas) con formato razonable (la verificación real es el correo de invitación).
pub fn email(raw: &str) -> Result<String, String> {
    let email = normalize_email(raw);
    let valid = email.chars().count() <= EMAIL_MAX
        && !email
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, ',' | ';' | '<' | '>'))
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with(['.', '-'])
                && !domain.ends_with(['.', '-'])
                && !domain.contains("..")
        });
    if valid {
        Ok(email)
    } else {
        Err("Ingresa un correo válido.".to_owned())
    }
}

/// Valida lo que vino. `required` exige nombre y correo (crear); al editar solo se valida lo presente.
pub fn validate(raw: &Raw, required: bool) -> Result<(Option<String>, Option<String>), Errors> {
    let mut errors = Errors::new();
    let mut check =
        |field: &str, value: &Option<String>, rule: fn(&str) -> Result<String, String>, label: &str| match value {
            Some(value) => match rule(value) {
                Ok(valid) => Some(valid),
                Err(message) => {
                    errors.push((field.to_owned(), message));
                    None
                }
            },
            None => {
                if required {
                    errors.push((field.to_owned(), format!("{label} es obligatorio.")));
                }
                None
            }
        };
    let name = check("name", &raw.name, name, "El nombre");
    let email = check("email", &raw.email, email, "El correo");
    if errors.is_empty() {
        Ok((name, email))
    } else {
        Err(errors)
    }
}
