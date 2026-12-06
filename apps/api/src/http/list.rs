//! Contrato de listas (D20, reglas 10 y 24): `ListQuery` reutilizable por todo CRUD.
//!
//! Parámetros: `page` (>= 1), `per_page` in {5,10,25,50} (5 por defecto), `search` (trim, <= 100, `ILIKE` con
//! escape), `sort` y `filter[<campo>]` de la lista blanca del recurso y `dir` in {asc,desc}. Cualquier valor
//! fuera de lista da 422. Búsqueda, filtros, selectores y paginación van SIEMPRE como parámetros enlazados;
//! la columna y la dirección del orden salen de fragmentos fijos de la lista blanca; el alcance se aplica
//! igual a los resultados y al total. Respuesta: `{ data, meta: { page, per_page, total, last_page } }`.

use laravel::db::{self, sqlx::AssertSqlSafe};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::auth::access::Bind;
use crate::http::support;

pub const PER_PAGE: [i64; 4] = [5, 10, 25, 50];
pub const SEARCH_MAX: usize = 100;
/// Tope de `page` (más allá de eso no hay datos reales y evita desbordes en `OFFSET`); se documenta en la spec.
pub const PAGE_MAX: i64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Asc,
    Desc,
}

impl Dir {
    fn sql(self) -> &'static str {
        match self {
            Dir::Asc => "ASC",
            Dir::Desc => "DESC",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum FilterKind {
    Int,
    Bool,
    /// Texto exacto.
    Text,
    /// Uno de estos valores.
    OneOf(&'static [&'static str]),
}

pub struct FilterSpec {
    /// Nombre en `filter[<name>]`.
    pub name: &'static str,
    /// Columna SQL fija (nunca viene de la petición).
    pub column: &'static str,
    pub kind: FilterKind,
}

/// Lista blanca de un recurso. Todo es `&'static str` escrito en el código.
pub struct ListSpec {
    /// `SELECT ... FROM ... [JOIN ...]` sin WHERE ni ORDER BY (las columnas a devolver).
    pub select: &'static str,
    /// `FROM ... [JOIN ...]` para el total (`SELECT count(*) <from>`).
    pub from: &'static str,
    /// `(nombre en ?sort=, fragmento SQL)`.
    pub sorts: &'static [(&'static str, &'static str)],
    pub default_sort: &'static str,
    pub default_dir: Dir,
    /// Columna única para desempatar y que la paginación sea estable.
    pub tiebreak: &'static str,
    pub search_columns: &'static [&'static str],
    pub filters: &'static [FilterSpec],
}

#[derive(Debug, Clone)]
pub struct ListQuery {
    pub page: i64,
    pub per_page: i64,
    pub search: Option<String>,
    sort_sql: &'static str,
    pub dir: Dir,
    filters: Vec<(&'static str, Bind)>,
}

/// Escapa `%`, `_` y el propio carácter de escape (`\`) para usarlo en `ILIKE ... ESCAPE '\'` (regla 24).
pub fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if bytes.get(i + 1..i + 3).is_some() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(byte) = hex {
                    out.push(byte);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Pares `clave=valor` decodificados de una query string.
pub fn parse_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

impl ListQuery {
    /// Valida la query string contra la lista blanca. `Err((campo, mensaje))` = 422.
    pub fn parse(query: &str, spec: &ListSpec) -> Result<Self, (String, String)> {
        let invalid = |field: &str, text: &str| Err((field.to_owned(), text.to_owned()));
        let mut list = ListQuery {
            page: 1,
            per_page: PER_PAGE[0],
            search: None,
            sort_sql: spec
                .sorts
                .iter()
                .find(|(name, _)| *name == spec.default_sort)
                .map_or(spec.tiebreak, |(_, sql)| sql),
            dir: spec.default_dir,
            filters: Vec::new(),
        };
        for (key, value) in parse_pairs(query) {
            match key.as_str() {
                "page" => match value.parse::<i64>() {
                    Ok(page) if (1..=PAGE_MAX).contains(&page) => list.page = page,
                    _ => return invalid("page", "La página no es válida."),
                },
                "per_page" => match value.parse::<i64>() {
                    Ok(per_page) if PER_PAGE.contains(&per_page) => list.per_page = per_page,
                    _ => return invalid("per_page", "Registros por página no válido (5, 10, 25 o 50)."),
                },
                "search" => {
                    let text = value.trim();
                    if text.chars().count() > SEARCH_MAX {
                        return invalid("search", "La búsqueda es demasiado larga (máximo 100 caracteres).");
                    }
                    list.search = (!text.is_empty()).then(|| text.to_owned());
                }
                "sort" => match spec.sorts.iter().find(|(name, _)| *name == value) {
                    Some((_, sql)) => list.sort_sql = sql,
                    None => return invalid("sort", "Orden no permitido."),
                },
                "dir" => match value.to_ascii_lowercase().as_str() {
                    "asc" => list.dir = Dir::Asc,
                    "desc" => list.dir = Dir::Desc,
                    _ => return invalid("dir", "Dirección no válida (asc o desc)."),
                },
                other => {
                    let name = other.strip_prefix("filter[").and_then(|rest| rest.strip_suffix(']'));
                    let Some(name) = name else {
                        if other.starts_with("filter") {
                            return invalid(other, "Filtro no permitido.");
                        }
                        continue; // parámetros desconocidos (selectores, etc.) los resuelve el handler
                    };
                    let Some(filter) = spec.filters.iter().find(|filter| filter.name == name) else {
                        return invalid(other, "Filtro no permitido.");
                    };
                    let bind = match filter.kind {
                        FilterKind::Int => value.parse::<i64>().map(Bind::Int).ok(),
                        FilterKind::Bool => match value.as_str() {
                            "1" | "true" => Some(Bind::Bool(true)),
                            "0" | "false" => Some(Bind::Bool(false)),
                            _ => None,
                        },
                        FilterKind::Text => {
                            (!value.is_empty() && value.chars().count() <= 255).then(|| Bind::Text(value.clone()))
                        }
                        FilterKind::OneOf(options) => {
                            options.contains(&value.as_str()).then(|| Bind::Text(value.clone()))
                        }
                    };
                    match bind {
                        Some(bind) => list.filters.push((filter.column, bind)),
                        None => return invalid(other, "Valor de filtro no válido."),
                    }
                }
            }
        }
        Ok(list)
    }

    /// WHERE + binds: alcance (ya con sus placeholders), filtros y búsqueda. Mismo fragmento para filas y total.
    fn where_clause(&self, spec: &ListSpec, scope_sql: String, mut binds: Vec<Bind>) -> (String, Vec<Bind>) {
        let mut parts = vec![scope_sql];
        for (column, bind) in &self.filters {
            binds.push(bind.clone());
            parts.push(format!("{column} = ${}", binds.len()));
        }
        if let Some(search) = &self.search
            && !spec.search_columns.is_empty()
        {
            binds.push(Bind::Text(format!("%{}%", escape_like(search))));
            let n = binds.len();
            let any = spec
                .search_columns
                .iter()
                .map(|column| format!("{column} ILIKE ${n} ESCAPE '\\'"))
                .collect::<Vec<_>>()
                .join(" OR ");
            parts.push(format!("({any})"));
        }
        (parts.join(" AND "), binds)
    }

    /// Ejecuta la consulta: filas de la página y total, con el mismo alcance y filtros.
    /// `scope_sql`/`scope_binds` salen de `Scope::sql` (placeholders `$1..`).
    pub async fn run(
        &self,
        spec: &ListSpec,
        scope_sql: String,
        scope_binds: Vec<Bind>,
    ) -> laravel::Result<(Vec<db::AnyRow>, i64)> {
        let (where_sql, mut binds) = self.where_clause(spec, scope_sql, scope_binds);
        let total_sql = format!("SELECT count(*) {} WHERE {where_sql}", spec.from);
        let total = bind_all(db::default_connection()?.query(AssertSqlSafe(total_sql)), &binds)
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

        let offset = (self.page - 1).saturating_mul(self.per_page);
        binds.push(Bind::Int(self.per_page));
        let limit = binds.len();
        binds.push(Bind::Int(offset));
        let off = binds.len();
        let rows_sql = format!(
            "{} WHERE {where_sql} ORDER BY {} {}, {} ASC LIMIT ${limit} OFFSET ${off}",
            spec.select,
            self.sort_sql,
            self.dir.sql(),
            spec.tiebreak,
        );
        let rows = bind_all(db::default_connection()?.query(AssertSqlSafe(rows_sql)), &binds)
            .select()
            .await?;
        Ok((rows, total))
    }

    /// `{ page, per_page, total, last_page }`.
    pub fn meta(&self, total: i64) -> Value {
        let last_page = ((total + self.per_page - 1) / self.per_page).max(1);
        json!({ "page": self.page, "per_page": self.per_page, "total": total, "last_page": last_page })
    }

    pub fn envelope(&self, data: Vec<Value>, total: i64) -> Response {
        Json(json!({ "data": data, "meta": self.meta(total) })).into_response()
    }
}

pub fn bind_all(mut query: db::AnyQuery<'static>, binds: &[Bind]) -> db::AnyQuery<'static> {
    for bind in binds {
        query = match bind {
            Bind::Int(value) => query.bind(*value),
            Bind::Text(value) => query.bind(value.clone()),
            Bind::Bool(value) => query.bind(*value),
        };
    }
    query
}

/// Selectores `institution_id` y `campus_id` de la query string (enteros positivos; 422 si no). Se validan después
/// contra el alcance con `Scope::select` (fuera del alcance = 404).
pub fn selectors(query: &str) -> Result<(Option<i64>, Option<i64>), (String, String)> {
    let mut found = (None, None);
    for (key, value) in parse_pairs(query) {
        let slot = match key.as_str() {
            "institution_id" => &mut found.0,
            "campus_id" => &mut found.1,
            _ => continue,
        };
        match value.parse::<i64>() {
            Ok(id) if id >= 1 => *slot = Some(id),
            _ => return Err((key, "Selector no válido.".to_owned())),
        }
    }
    Ok(found)
}

/// Respuesta de un selector fallido: 422 si no es válido, 404 si está fuera del alcance.
pub fn selector_error(error: crate::auth::access::SelectorError) -> Response {
    match error {
        crate::auth::access::SelectorError::Invalid => support::validation("selector", "Selector no válido."),
        crate::auth::access::SelectorError::OutOfScope => support::message(404, "No encontrado."),
    }
}

/// 422 de una lista (`{ message, errors }`).
pub fn invalid(error: (String, String)) -> Response {
    support::validation(&error.0, &error.1)
}
