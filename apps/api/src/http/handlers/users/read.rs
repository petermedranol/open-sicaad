//! Lectura: lista (contrato estándar de listas) y detalle.

use laravel::auth::Auth;
use laravel::prelude::*;

use super::{not_found, present};
use crate::auth::AuthUser;
use crate::auth::access::{self, Scope};
use crate::http::list::{Dir, FilterKind, FilterSpec, ListQuery, ListSpec, invalid, parse_pairs, selector_error};
use crate::users::MENU;
use crate::users::view::{self, UserRecord};

const SPEC: ListSpec = ListSpec {
    select: view::SELECT,
    from: view::FROM,
    sorts: &[
        ("name", "lower(u.name)"),
        ("email", "lower(u.email)"),
        ("created_at", "u.created_at"),
        ("last_login_at", "u.last_login_at"),
    ],
    default_sort: "name",
    default_dir: Dir::Asc,
    tiebreak: "u.id",
    search_columns: &["u.name", "u.email"],
    filters: &[
        FilterSpec {
            name: "status",
            column: view::STATUS_SQL,
            kind: FilterKind::OneOf(&["active", "inactive", "invited", "deleted"]),
        },
        // Selectores de alcance: además de filtrar se validan contra el alcance (`Scope::select`).
        FilterSpec {
            name: "campus_id",
            column: "u.campus_id",
            kind: FilterKind::Int,
        },
        FilterSpec {
            name: "institution_id",
            column: "u.institution_id",
            kind: FilterKind::Int,
        },
    ],
};

/// `GET /api/users`
pub async fn index(auth: Auth<AuthUser>, request: Request) -> laravel::Result<Response> {
    let actor = auth.user().await?.or_abort(401)?;
    let context = access::current(actor.id).await?;
    let query = request.uri().query().unwrap_or("");
    let list = match ListQuery::parse(query, &SPEC) {
        Ok(list) => list,
        Err(error) => return Ok(invalid(error)),
    };
    let pairs = parse_pairs(query);
    let value = |name: &str| {
        pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    // `deleted`, `campus_id` e `institution_id` exigen nivel (super_admin+ / super_admin+ / platform_admin).
    let wants_deleted = value("filter[status]") == Some("deleted");
    if wants_deleted && !context.allows(MENU, "super_admin") {
        return Ok(invalid((
            "filter[status]".to_owned(),
            "Filtro no permitido.".to_owned(),
        )));
    }
    let id = |name: &str| value(name).and_then(|raw| raw.parse::<i64>().ok());
    let scope = match context
        .scope(MENU)
        .select(id("filter[institution_id]"), id("filter[campus_id]"))
        .await?
    {
        Ok(scope) => scope,
        Err(error) => return Ok(selector_error(error)),
    };
    let mut binds = Vec::new();
    let mut scope_sql = scope.sql("u.institution_id", "u.campus_id", &mut binds);
    if !wants_deleted {
        scope_sql.push_str(" AND u.deleted_at IS NULL");
    }
    let (rows, total) = list.run(&SPEC, scope_sql, binds).await?;
    let mut data = Vec::new();
    for row in &rows {
        data.push(UserRecord::from_row(row)?.json(&context));
    }
    Ok(list.envelope(data, total))
}

/// `GET /api/users/{id}`: fuera de alcance (o eliminado para quien no puede verlo) = 404.
pub async fn show(auth: Auth<AuthUser>, Params(id): Params<i64>) -> laravel::Result<Response> {
    let actor = auth.user().await?.or_abort(401)?;
    let context = access::current(actor.id).await?;
    let Some(record) = view::fetch(id).await? else {
        return Ok(not_found());
    };
    let scope: Scope = context.scope(MENU);
    if !scope.allows(record.institution_id, record.campus_id)
        || (record.deleted_at.is_some() && !context.allows(MENU, "super_admin"))
    {
        return Ok(not_found());
    }
    present(actor.id, id, 200).await
}
