//! Auditoría genérica (docs/users/01, reglas 8, 22 y 23): `audit_logs` con listas blancas TIPADAS por entidad
//! y acción para `changes` y `meta`. Es estricta: un campo, una clave o un tipo fuera de la lista, o un fallo
//! al insertar, devuelven `Err` y, como se llama dentro de la transacción del cambio, la revierten (sin
//! "best effort"). Nunca se guardan contraseñas, hashes, tokens ni secretos: no están en ninguna lista.
//!
//! No confundir con `auth::audit` (eventos de autenticación en `auth_events`).

use laravel::db;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Texto de hasta N caracteres.
    Text(usize),
    Int,
    Bool,
}

pub struct ActionSpec {
    pub action: &'static str,
    /// Campos que pueden aparecer en `changes` (`{campo: [antes, después]}`).
    pub changes: &'static [(&'static str, Kind)],
    /// Claves que pueden aparecer en `meta`.
    pub meta: &'static [(&'static str, Kind)],
}

pub struct EntitySpec {
    pub entity_type: &'static str,
    /// Menú que protege el historial de este tipo (`reader` como mínimo).
    pub menu_key: &'static str,
    pub actions: &'static [ActionSpec],
}

const USER_FIELDS: &[(&str, Kind)] = &[
    ("name", Kind::Text(255)),
    ("email", Kind::Text(255)),
    ("institution_id", Kind::Int),
    ("campus_id", Kind::Int),
    ("is_active", Kind::Bool),
];

/// Registro de tipos auditables (`entity_type -> menu_key`, regla 9).
pub const ENTITIES: &[EntitySpec] = &[
    EntitySpec {
        entity_type: "user",
        menu_key: "settings.users",
        actions: &[
            ActionSpec {
                action: "created",
                changes: USER_FIELDS,
                meta: &[],
            },
            ActionSpec {
                action: "updated",
                changes: &[("name", Kind::Text(255)), ("email", Kind::Text(255))],
                meta: &[],
            },
            ActionSpec {
                action: "deactivated",
                changes: &[("is_active", Kind::Bool)],
                meta: &[],
            },
            ActionSpec {
                action: "reactivated",
                changes: &[("is_active", Kind::Bool)],
                meta: &[],
            },
            ActionSpec {
                action: "deleted",
                changes: &[("is_active", Kind::Bool)],
                meta: &[],
            },
            ActionSpec {
                action: "restored",
                changes: &[("is_active", Kind::Bool)],
                meta: &[],
            },
            ActionSpec {
                action: "transferred",
                changes: &[("institution_id", Kind::Int), ("campus_id", Kind::Int)],
                meta: &[],
            },
            ActionSpec {
                action: "invitation_sent",
                changes: &[],
                meta: &[],
            },
            ActionSpec {
                action: "password_reset_sent",
                changes: &[],
                meta: &[],
            },
            ActionSpec {
                action: "sessions_closed",
                changes: &[],
                meta: &[("count", Kind::Int)],
            },
            // Cierre de TODAS las sesiones por un administrador (spec 03 regla 7).
            ActionSpec {
                action: "sessions_revoked",
                changes: &[],
                meta: &[("count", Kind::Int)],
            },
            // La persona invitada definió su contraseña (actor = ella misma).
            ActionSpec {
                action: "invitation_accepted",
                changes: &[],
                meta: &[],
            },
        ],
    },
    // Accesos de un usuario (entity_id = id del usuario); `meta.menu_key` dice de qué menú.
    EntitySpec {
        entity_type: "access",
        menu_key: "settings.accesses",
        actions: &[
            ActionSpec {
                action: "granted",
                changes: &[("level", Kind::Text(30))],
                meta: &[("menu_key", Kind::Text(100))],
            },
            ActionSpec {
                action: "changed",
                changes: &[("level", Kind::Text(30))],
                meta: &[("menu_key", Kind::Text(100))],
            },
            ActionSpec {
                action: "revoked",
                changes: &[("level", Kind::Text(30))],
                meta: &[("menu_key", Kind::Text(100))],
            },
        ],
    },
];

pub fn entity(entity_type: &str) -> Option<&'static EntitySpec> {
    ENTITIES.iter().find(|spec| spec.entity_type == entity_type)
}

/// Lo que se audita. `before`/`after` son objetos con los valores (`Null` antes de crear); de `after` (o de
/// `before` si no hay) salen `institution_id`/`campus_id` del registro (los vigentes al evento, regla 22) y,
/// si en un traslado difieren de los de `before`, el origen.
pub struct Record<'a> {
    pub actor: Option<i64>,
    pub entity_type: &'a str,
    pub entity_id: i64,
    pub action: &'a str,
    pub before: &'a Value,
    pub after: &'a Value,
    /// Campos candidatos (deben estar en la lista blanca de la acción); solo se guardan los que cambiaron.
    pub fields: &'a [&'a str],
    pub meta: Value,
    pub ip: Option<&'a str>,
}

fn matches(kind: Kind, value: &Value) -> bool {
    match kind {
        Kind::Text(max) => value.as_str().is_some_and(|text| text.chars().count() <= max),
        Kind::Int => value.is_i64() || value.is_u64(),
        Kind::Bool => value.is_boolean(),
    }
}

fn scope_of(value: &Value) -> Option<(Option<i64>, Option<i64>)> {
    let object = value.as_object()?;
    let institution = object.get("institution_id")?.as_i64();
    institution?;
    Some((institution, object.get("campus_id").and_then(Value::as_i64)))
}

/// Valida y construye `changes` y `meta`. Pura, para poder probarla sin base de datos.
pub fn build(record: &Record<'_>) -> Result<(Value, Value), String> {
    let spec =
        entity(record.entity_type).ok_or_else(|| format!("tipo auditable desconocido: {}", record.entity_type))?;
    let action = spec
        .actions
        .iter()
        .find(|action| action.action == record.action)
        .ok_or_else(|| format!("acción desconocida para {}: {}", spec.entity_type, record.action))?;

    // Un traslado exige origen y destino COMPLETOS (institución y plantel, este último puede ser null): si no, el
    // historial no podría exigir alcance sobre ambos extremos (regla 22).
    if record.action == "transferred" {
        for (name, side) in [("before", record.before), ("after", record.after)] {
            let complete = side.get("institution_id").is_some_and(Value::is_i64)
                && side
                    .get("campus_id")
                    .is_some_and(|campus| campus.is_null() || campus.is_i64());
            if !complete {
                return Err(format!("transferred exige {name}.institution_id y {name}.campus_id"));
            }
        }
    }

    let mut changes = Map::new();
    for field in record.fields {
        let Some((_, kind)) = action.changes.iter().find(|(name, _)| name == field) else {
            return Err(format!(
                "campo fuera de la lista blanca de {}.{}: {field}",
                spec.entity_type, action.action
            ));
        };
        let before = record.before.get(field).cloned().unwrap_or(Value::Null);
        let after = record.after.get(field).cloned().unwrap_or(Value::Null);
        if before == after {
            continue;
        }
        for value in [&before, &after] {
            if !value.is_null() && !matches(*kind, value) {
                return Err(format!(
                    "tipo inválido en {}.{}: {field}",
                    spec.entity_type, action.action
                ));
            }
        }
        changes.insert((*field).to_owned(), json!([before, after]));
    }

    let mut meta = Map::new();
    if let Some(object) = record.meta.as_object() {
        for (key, value) in object {
            let Some((_, kind)) = action.meta.iter().find(|(name, _)| name == key) else {
                return Err(format!(
                    "clave de meta fuera de la lista blanca de {}.{}: {key}",
                    spec.entity_type, action.action
                ));
            };
            if !matches(*kind, value) {
                return Err(format!(
                    "tipo inválido en meta de {}.{}: {key}",
                    spec.entity_type, action.action
                ));
            }
            meta.insert(key.clone(), value.clone());
        }
    } else if !record.meta.is_null() {
        return Err("meta debe ser un objeto".to_owned());
    }
    Ok((Value::Object(changes), Value::Object(meta)))
}

/// Inserta el registro DENTRO de la transacción en curso. `Err` = el llamador debe abortar (rollback).
pub async fn record(record: Record<'_>) -> laravel::Result<()> {
    let (changes, meta) =
        build(&record).map_err(|message| laravel::abort_with(500, format!("auditoría: {message}")))?;
    // Una actualización sin cambios no deja registro.
    if record.action == "updated" && changes.as_object().is_some_and(Map::is_empty) {
        return Ok(());
    }
    let after = scope_of(record.after);
    let before = scope_of(record.before);
    let (current, origin) = match (after, before) {
        (Some(after), Some(before)) if after != before || record.action == "transferred" => (Some(after), Some(before)),
        (Some(after), _) => (Some(after), None),
        (None, before) => (before, None),
    };
    let (institution_id, campus_id) = current.unwrap_or((None, None));
    let (origin_institution, origin_campus) = origin.unwrap_or((None, None));
    let (actor, entity_type, entity_id, action, ip) = (
        record.actor,
        record.entity_type,
        record.entity_id,
        record.action,
        record.ip,
    );
    let (changes, meta) = (changes.to_string(), meta.to_string());
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO audit_logs (institution_id, campus_id, origin_institution_id, origin_campus_id, actor_user_id, \
            entity_type, entity_id, action, changes, meta, ip, created_at) \
         VALUES ({institution_id}, {campus_id}, {origin_institution}, {origin_campus}, {actor}, \
            {entity_type}, {entity_id}, {action}, {changes}::jsonb, {meta}::jsonb, {ip}::inet, {now})"
    )
    .insert()
    .await?;
    Ok(())
}
