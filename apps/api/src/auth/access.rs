//! Modelo de acceso por niveles por menú (docs/users/01 + Rev. 2): un único punto de decisión.
//!
//! - `AccessContext` se carga UNA vez por petición (`current`, memoizado con `#[laravel::once]`) con una sola
//!   consulta y lo usan el 2FA, `menu.access` y el alcance (regla 18). Las escrituras no se fían de él: vuelven
//!   a cargarlo (`AccessContext::load`) dentro de su transacción con la fila del usuario bloqueada.
//! - Toda comparación de niveles es por PRIORIDAD (regla 12), nunca por nombre.
//! - Alcance sin concesión o sin datos suficientes = vacío (regla 16), jamás "sin filtro".

use std::sync::Arc;

use laravel::db;
use serde_json::Value;

pub const READER: &str = "reader";
pub const SUPER_ADMIN: &str = "super_admin";
pub const PLATFORM_ADMIN: &str = "platform_admin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    pub key: String,
    pub name: String,
    pub priority: i32,
}

/// Concesión persistida de un menú (la fila existe aunque el menú esté inactivo).
#[derive(Debug, Clone)]
pub struct Grant {
    pub menu_key: String,
    pub menu_active: bool,
    pub is_self: bool,
    pub level: Option<Level>,
}

#[derive(Debug, Clone)]
pub struct AccessContext {
    pub user_id: i64,
    /// `None` si el usuario no existe: sin datos suficientes el alcance es vacío.
    pub institution_id: Option<i64>,
    pub campus_id: Option<i64>,
    pub grants: Vec<Grant>,
    /// Catálogo de niveles (clave -> prioridad), de la misma consulta.
    pub catalog: Vec<Level>,
}

#[derive(db::FromRow)]
struct GrantRow {
    institution_id: Option<i64>,
    campus_id: Option<i64>,
    menu_key: String,
    menu_active: bool,
    is_self: bool,
    level_key: Option<String>,
    level_name: Option<String>,
    level_priority: Option<i32>,
    catalog: String,
}

impl AccessContext {
    /// Carga el contexto del usuario con UNA consulta (usuario + todos los menús + sus concesiones + catálogo).
    pub async fn load(user_id: i64) -> laravel::Result<Self> {
        let rows: Vec<GrantRow> = db::query!(
            "SELECT u.institution_id, u.campus_id, m.key AS menu_key, m.is_active AS menu_active, m.is_self, \
                    al.key AS level_key, al.name AS level_name, al.priority AS level_priority, \
                    (SELECT coalesce(json_agg(json_build_object('key', c.key, 'name', c.name, 'priority', c.priority)), '[]'::json)::text \
                       FROM access_levels c) AS catalog \
             FROM users u CROSS JOIN menus m \
             LEFT JOIN menu_user_access mua ON mua.menu_id = m.id AND mua.user_id = u.id \
             LEFT JOIN access_levels al ON al.id = mua.access_level_id \
             WHERE u.id = {user_id} AND u.deleted_at IS NULL ORDER BY m.sort_order, m.id"
        )
        .select_as()
        .await?;
        let mut context = Self {
            user_id,
            institution_id: None,
            campus_id: None,
            grants: Vec::new(),
            catalog: Vec::new(),
        };
        for row in rows {
            if context.catalog.is_empty() {
                context.catalog = parse_catalog(&row.catalog);
            }
            context.institution_id = row.institution_id;
            context.campus_id = row.campus_id;
            let level = match (row.level_key, row.level_name, row.level_priority) {
                (Some(key), Some(name), Some(priority)) => Some(Level { key, name, priority }),
                _ => None,
            };
            context.grants.push(Grant {
                menu_key: row.menu_key,
                menu_active: row.menu_active,
                is_self: row.is_self,
                level,
            });
        }
        Ok(context)
    }

    fn level_by_key(&self, key: &str) -> Option<&Level> {
        self.catalog.iter().find(|level| level.key == key)
    }

    /// Prioridad de un nivel por clave. Desconocido = inalcanzable (nadie lo cumple).
    pub fn rank(&self, key: &str) -> i32 {
        self.level_by_key(key).map_or(i32::MAX, |level| level.priority)
    }

    /// Regla 1: el menú debe existir y estar activo; luego la fila de `menu_user_access`. Sin fila = `None`;
    /// un menú `is_self` da `reader` implícito.
    pub fn level(&self, menu_key: &str) -> Option<Level> {
        let grant = self
            .grants
            .iter()
            .find(|grant| grant.menu_key == menu_key && grant.menu_active)?;
        match (&grant.level, grant.is_self) {
            (Some(level), _) => Some(level.clone()),
            (None, true) => self.level_by_key(READER).cloned(),
            (None, false) => None,
        }
    }

    /// Regla 2: ¿tiene al menos `min_level` en el menú? Mínimo desconocido = no.
    pub fn allows(&self, menu_key: &str, min_level: &str) -> bool {
        let min = self.rank(min_level);
        self.level(menu_key).is_some_and(|level| level.priority >= min)
    }

    /// Mayor nivel en CUALQUIER menú (también inactivos); solo para mostrar y para la jerarquía.
    pub fn max_level(&self) -> Option<Level> {
        self.grants
            .iter()
            .filter_map(|grant| grant.level.as_ref())
            .max_by_key(|level| level.priority)
            .cloned()
    }

    /// Regla 3 (D18) y 16: alcance de DATOS del usuario en un menú. Exige una concesión persistida: los menús
    /// `is_self` dan visibilidad (`level`), nunca alcance (un usuario sin fila obtiene `Scope::EMPTY`).
    pub fn scope(&self, menu_key: &str) -> Scope {
        let grant = self
            .grants
            .iter()
            .find(|grant| grant.menu_key == menu_key && grant.menu_active);
        let (Some(level), Some(institution)) = (grant.and_then(|grant| grant.level.as_ref()), self.institution_id)
        else {
            return Scope::EMPTY;
        };
        if level.priority >= self.rank(PLATFORM_ADMIN) {
            Scope {
                institutions: Institutions::All,
                campuses: Campuses::All,
            }
        } else if level.priority >= self.rank(SUPER_ADMIN) {
            Scope {
                institutions: Institutions::One(institution),
                campuses: Campuses::All,
            }
        } else {
            Scope {
                institutions: Institutions::One(institution),
                campuses: self.campus_id.map_or(Campuses::None, Campuses::One),
            }
        }
    }

    /// Regla 5/17: ¿exige 2FA? `platform_admin` en cualquier concesión persistida (aunque el menú esté inactivo),
    /// siempre; o alguna regla de `TWO_FACTOR_REQUIRED` (`nivel:menu|*`) sobre las concesiones persistidas.
    /// Un valor de configuración inválido o un nivel desconocido = exigir.
    pub fn two_factor_required(&self, rules: &str) -> bool {
        let platform = self.rank(PLATFORM_ADMIN);
        if self
            .grants
            .iter()
            .any(|g| g.level.as_ref().is_some_and(|l| l.priority >= platform))
        {
            return true;
        }
        let Ok(rules) = parse_two_factor_rules(rules) else {
            return true;
        };
        rules.iter().any(|(level, menu)| {
            let min = self.rank(level);
            self.grants.iter().any(|grant| {
                grant.level.as_ref().is_some_and(|l| l.priority >= min)
                    && menu.as_deref().is_none_or(|menu| menu == grant.menu_key)
            })
        })
    }
}

fn parse_catalog(json: &str) -> Vec<Level> {
    serde_json::from_str::<Vec<Value>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            Some(Level {
                key: item.get("key")?.as_str()?.to_owned(),
                name: item.get("name")?.as_str()?.to_owned(),
                priority: i32::try_from(item.get("priority")?.as_i64()?).ok()?,
            })
        })
        .collect()
}

/// Contexto de la petición en curso (una consulta por petición; memoizado por usuario).
#[laravel::once]
pub async fn current(user_id: i64) -> laravel::Result<Arc<AccessContext>> {
    Ok(Arc::new(AccessContext::load(user_id).await?))
}

/// `TWO_FACTOR_REQUIRED`: lista `nivel:menu|*` separada por comas (regla 5).
pub fn parse_two_factor_rules(raw: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut rules = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|part| !part.is_empty()) {
        let Some((level, menu)) = part.split_once(':') else {
            return Err(format!("regla `{part}` sin `nivel:menu`"));
        };
        let (level, menu) = (level.trim(), menu.trim());
        if level.is_empty() || menu.is_empty() {
            return Err(format!("regla `{part}` incompleta"));
        }
        rules.push((level.to_owned(), (menu != "*").then(|| menu.to_owned())));
    }
    Ok(rules)
}

/// Valida `TWO_FACTOR_REQUIRED` contra el catálogo (niveles y, si se conocen, menús existentes).
pub fn validate_two_factor_rules(raw: &str, levels: &[&str], menus: Option<&[String]>) -> Result<(), String> {
    for (level, menu) in parse_two_factor_rules(raw)? {
        if !levels.contains(&level.as_str()) {
            return Err(format!("nivel desconocido `{level}`"));
        }
        if let (Some(menu), Some(menus)) = (menu, menus)
            && !menus.contains(&menu)
        {
            return Err(format!("menú desconocido `{menu}`"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// Alcance (regla 3, 16, 24)
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Institutions {
    All,
    One(i64),
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Campuses {
    All,
    One(i64),
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub institutions: Institutions,
    pub campuses: Campuses,
}

/// Valor enlazado de una consulta dinámica (siempre parámetros, nunca SQL).
#[derive(Debug, Clone, PartialEq)]
pub enum Bind {
    Int(i64),
    Text(String),
    Bool(bool),
}

/// Fallo de un selector de alcance: 422 si no es válido, 404 si está fuera del alcance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorError {
    Invalid,
    OutOfScope,
}

impl Scope {
    /// Sin concesión o sin datos: no ve nada.
    pub const EMPTY: Scope = Scope {
        institutions: Institutions::None,
        campuses: Campuses::None,
    };

    pub fn allows(&self, institution_id: i64, campus_id: Option<i64>) -> bool {
        let institution = match self.institutions {
            Institutions::All => true,
            Institutions::One(id) => id == institution_id,
            Institutions::None => false,
        };
        let campus = match self.campuses {
            Campuses::All => true,
            Campuses::One(id) => campus_id == Some(id),
            Campuses::None => false,
        };
        institution && campus
    }

    /// Objeto por id: 404 (no se revela su existencia) si está fuera del alcance.
    pub fn assert(&self, institution_id: i64, campus_id: Option<i64>) -> laravel::Result<()> {
        if self.allows(institution_id, campus_id) {
            Ok(())
        } else {
            Err(laravel::abort(404))
        }
    }

    /// Fragmento SQL con placeholders `$n` (columnas fijas del código, valores siempre enlazados). Se aplica
    /// igual a resultados y total (regla 24).
    pub fn sql(&self, institution_col: &'static str, campus_col: &'static str, binds: &mut Vec<Bind>) -> String {
        let institution = match self.institutions {
            Institutions::All => "TRUE".to_owned(),
            Institutions::One(id) => {
                binds.push(Bind::Int(id));
                format!("{institution_col} = ${}", binds.len())
            }
            Institutions::None => "FALSE".to_owned(),
        };
        let campus = match self.campuses {
            Campuses::All => "TRUE".to_owned(),
            Campuses::One(id) => {
                binds.push(Bind::Int(id));
                format!("{campus_col} = ${}", binds.len())
            }
            Campuses::None => "FALSE".to_owned(),
        };
        format!("({institution} AND {campus})")
    }

    /// Selectores `institution_id` (solo platform_admin: alcance de instituciones `All`) y `campus_id` (super_admin+:
    /// alcance de planteles `All`). Con nivel insuficiente, aunque el id sea el propio: `Invalid` (422); con nivel
    /// suficiente pero fuera de alcance o inexistente: `OutOfScope` (404). Sin selector = todo lo permitido.
    /// Devuelve un alcance más estrecho.
    pub async fn select(
        &self,
        institution: Option<i64>,
        campus: Option<i64>,
    ) -> laravel::Result<Result<Scope, SelectorError>> {
        let mut scope = *self;
        if institution.is_some_and(|id| id < 1) || campus.is_some_and(|id| id < 1) {
            return Ok(Err(SelectorError::Invalid));
        }
        if let Some(id) = institution {
            scope.institutions = match self.institutions {
                Institutions::All => {
                    if db::query!("SELECT 1 FROM institutions WHERE id = {id}")
                        .select_one()
                        .await?
                        .is_none()
                    {
                        return Ok(Err(SelectorError::OutOfScope));
                    }
                    Institutions::One(id)
                }
                _ => return Ok(Err(SelectorError::Invalid)),
            };
        }
        if let Some(id) = campus {
            scope.campuses = match self.campuses {
                Campuses::All => {
                    let belongs = match scope.institutions {
                        Institutions::All => db::query!("SELECT 1 FROM campuses WHERE id = {id}")
                            .select_one()
                            .await?
                            .is_some(),
                        Institutions::One(institution_id) => {
                            db::query!("SELECT 1 FROM campuses WHERE id = {id} AND institution_id = {institution_id}")
                                .select_one()
                                .await?
                                .is_some()
                        }
                        Institutions::None => false,
                    };
                    if !belongs {
                        return Ok(Err(SelectorError::OutOfScope));
                    }
                    Campuses::One(id)
                }
                _ => return Ok(Err(SelectorError::Invalid)),
            };
        }
        Ok(Ok(scope))
    }
}

// ---------------------------------------------------------------------------------------------------------
// Jerarquía (regla 4 + 13)
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manage {
    Allowed,
    /// Fuera de alcance (o inexistente): 404.
    NotFound,
    /// El objetivo tiene un nivel máximo mayor que el del actor en el menú de la operación: 403.
    Forbidden,
}

/// Datos del objetivo leídos de la base (nunca de la petición).
#[derive(Debug, Clone, Copy)]
pub struct Target {
    pub id: i64,
    pub institution_id: i64,
    pub campus_id: Option<i64>,
    /// Prioridad del mayor nivel del objetivo en CUALQUIER menú, incluidos los inactivos (regla 13).
    pub max_priority: i32,
}

/// Lee al objetivo (no borrado). Dentro de una transacción con la fila bloqueada, el valor es el vigente.
pub async fn target(id: i64) -> laravel::Result<Option<Target>> {
    target_in(id, false).await
}

/// Como `target`, pero `deleted = true` lee a un usuario ELIMINADO (para restaurarlo) en vez de uno vivo.
pub async fn target_in(id: i64, deleted: bool) -> laravel::Result<Option<Target>> {
    let row = db::query!(
        "SELECT u.institution_id, u.campus_id, \
                coalesce((SELECT max(al.priority) FROM menu_user_access mua JOIN access_levels al ON al.id = mua.access_level_id \
                          WHERE mua.user_id = u.id), 0) AS max_priority \
         FROM users u WHERE u.id = {id} AND (u.deleted_at IS NOT NULL) = {deleted}"
    )
    .select_one()
    .await?;
    row.map(|row| -> laravel::Result<Target> {
        Ok(Target {
            id,
            institution_id: row.try_get("institution_id")?,
            campus_id: row.try_get("campus_id")?,
            max_priority: row.try_get("max_priority")?,
        })
    })
    .transpose()
}

/// Regla 4/13: ¿puede el actor gestionar al objetivo con la operación de `menu_key`?
/// Fuera de alcance -> `NotFound`; nivel máximo del objetivo mayor que el del actor en el menú -> `Forbidden`.
pub fn can_manage(actor: &AccessContext, target: &Target, menu_key: &str) -> Manage {
    if !actor.scope(menu_key).allows(target.institution_id, target.campus_id) {
        return Manage::NotFound;
    }
    match actor.level(menu_key) {
        Some(level) if target.max_priority <= level.priority => Manage::Allowed,
        _ => Manage::Forbidden,
    }
}
