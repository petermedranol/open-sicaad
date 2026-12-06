//! `GET /api/audit/{entity_type}/{entity_id}` (regla 9): historial genérico de un registro.
//!
//! El menú depende del tipo (`audit::ENTITIES`): se necesita `reader` en él, y el alcance del lector se aplica
//! sobre los valores GUARDADOS en cada fila (institución/plantel vigentes al evento) y, en traslados, también
//! sobre el origen (regla 22), igual a filas y total.

use laravel::auth::Auth;
use laravel::db::{self, sqlx::AssertSqlSafe};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::audit;
use crate::auth::AuthUser;
use crate::auth::access;
use crate::http::list::{
    Dir, FilterKind, FilterSpec, ListQuery, ListSpec, bind_all, invalid, parse_pairs, selector_error, selectors,
};
use crate::http::support;

const SPEC: ListSpec = ListSpec {
    select: "SELECT a.id, a.action, a.changes::text AS changes, a.meta::text AS meta, a.created_at, \
                    a.actor_user_id, u.name AS actor_name \
             FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_user_id",
    from: "FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_user_id",
    sorts: &[("created_at", "a.created_at")],
    default_sort: "created_at",
    default_dir: Dir::Desc,
    tiebreak: "a.id",
    search_columns: &[],
    filters: &[FilterSpec {
        name: "action",
        column: "a.action",
        kind: FilterKind::Text,
    }],
};

pub async fn index(
    auth: Auth<AuthUser>,
    Params((entity_type, entity_id)): Params<(String, i64)>,
    request: Request,
) -> laravel::Result<Response> {
    let actor = auth.user().await?.or_abort(401)?;
    // Tipo desconocido: 404 (no se revela el registro de tipos).
    let Some(entity) = audit::entity(&entity_type) else {
        return Ok(support::message(404, "No encontrado."));
    };
    let context = access::current(actor.id).await?;
    if !context.allows(entity.menu_key, access::READER) {
        return Ok(support::message(403, "No tienes acceso a este recurso."));
    }
    let query = request.uri().query().unwrap_or("");
    // El historial no tiene búsqueda: se rechaza en vez de ignorarla en silencio.
    if parse_pairs(query).iter().any(|(key, _)| key == "search") {
        return Ok(invalid((
            "search".to_owned(),
            "El historial no admite búsqueda.".to_owned(),
        )));
    }
    let list = match ListQuery::parse(query, &SPEC) {
        Ok(list) => list,
        Err(error) => return Ok(invalid(error)),
    };
    // Selectores: solo con el nivel suficiente (422 si no), validados contra el alcance (404 si está fuera).
    let (institution, campus) = match selectors(query) {
        Ok(selected) => selected,
        Err(error) => return Ok(invalid(error)),
    };
    let scope = match context.scope(entity.menu_key).select(institution, campus).await? {
        Ok(scope) => scope,
        Err(error) => return Ok(selector_error(error)),
    };
    let mut binds = Vec::new();
    let current = scope.sql("a.institution_id", "a.campus_id", &mut binds);
    // Un traslado guarda origen y destino: solo lo ve quien tenga alcance sobre ambos.
    let origin_scope = scope.sql("a.origin_institution_id", "a.origin_campus_id", &mut binds);
    let predicate = format!(
        "a.entity_type = ${} AND a.entity_id = ${} AND {current} \
         AND (a.action <> 'transferred' OR (a.origin_institution_id IS NOT NULL AND {origin_scope}))",
        binds.len() + 1,
        binds.len() + 2
    );
    binds.push(access::Bind::Text(entity.entity_type.to_owned()));
    binds.push(access::Bind::Int(entity_id));
    // Visibilidad: se decide con el historial ACCESIBLE antes de filtros y paginación. Sin filas visibles, 404
    // uniforme (esté o no la cuenta en el alcance actual); con filas, el contrato de listas (un filtro puede dar 200 vacío).
    let visible = bind_all(
        db::default_connection()?.query(AssertSqlSafe(format!(
            "SELECT count(*) FROM audit_logs a WHERE {predicate}"
        ))),
        &binds,
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    if visible == 0 {
        return Ok(support::message(404, "No encontrado."));
    }
    let (rows, total) = list.run(&SPEC, predicate, binds).await?;
    let mut data = Vec::new();
    for row in rows {
        let actor_id: Option<i64> = row.try_get("actor_user_id")?;
        let actor_name: Option<String> = row.try_get("actor_name")?;
        let created_at: Timestamp = row.try_get("created_at")?;
        data.push(json!({
            "id": row.try_get::<i64>("id")?,
            "action": row.try_get::<String>("action")?,
            "changes": serde_json::from_str::<Value>(&row.try_get::<String>("changes")?).unwrap_or(Value::Null),
            "meta": serde_json::from_str::<Value>(&row.try_get::<String>("meta")?).unwrap_or(Value::Null),
            "actor": actor_id.map(|id| json!({ "id": id, "name": actor_name })),
            "created_at": created_at.to_string(),
        }));
    }
    Ok(list.envelope(data, total))
}
