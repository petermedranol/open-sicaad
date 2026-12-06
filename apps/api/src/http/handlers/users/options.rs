//! Opciones para los selects del formulario y los filtros.

use laravel::auth::Auth;
use laravel::db::{self, sqlx::AssertSqlSafe};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::auth::AuthUser;
use crate::auth::access;
use crate::http::list::{bind_all, invalid, parse_pairs, selector_error};
use crate::users::MENU;

/// `GET /api/campuses/options[?institution_id=]` -> `[ { id, code, name } ]` dentro del alcance. El selector de
/// institución solo lo usa un platform_admin (con menos nivel, 422; inexistente, 404).
pub async fn campuses(auth: Auth<AuthUser>, request: Request) -> laravel::Result<Response> {
    let actor = auth.user().await?.or_abort(401)?;
    let context = access::current(actor.id).await?;
    let institution = match parse_pairs(request.uri().query().unwrap_or(""))
        .into_iter()
        .find(|(key, _)| key == "institution_id")
    {
        Some((key, value)) => match value.parse::<i64>() {
            Ok(id) if id >= 1 => Some(id),
            _ => return Ok(invalid((key, "Selector no válido.".to_owned()))),
        },
        None => None,
    };
    let scope = match context.scope(MENU).select(institution, None).await? {
        Ok(scope) => scope,
        Err(error) => return Ok(selector_error(error)),
    };
    let mut binds = Vec::new();
    let condition = scope.sql("institution_id", "id", &mut binds);
    let sql = format!("SELECT id, code, name FROM campuses WHERE is_active AND {condition} ORDER BY code, id");
    let rows = bind_all(db::default_connection()?.query(AssertSqlSafe(sql)), &binds)
        .select()
        .await?;
    let mut options: Vec<Value> = Vec::new();
    for row in rows {
        options.push(json!({
            "id": row.try_get::<i64>("id")?,
            "code": row.try_get::<String>("code")?,
            "name": row.try_get::<String>("name")?,
        }));
    }
    Ok(Json(Value::Array(options)).into_response())
}

/// `GET /api/institutions/options` -> `[ { id, short_name, name } ]` activas (solo platform_admin: lo exige la ruta).
pub async fn institutions() -> laravel::Result<Response> {
    let rows = db::query!("SELECT id, short_name, name FROM institutions WHERE is_active ORDER BY short_name, id")
        .select()
        .await?;
    let mut options: Vec<Value> = Vec::new();
    for row in rows {
        options.push(json!({
            "id": row.try_get::<i64>("id")?,
            "short_name": row.try_get::<String>("short_name")?,
            "name": row.try_get::<String>("name")?,
        }));
    }
    Ok(Json(Value::Array(options)).into_response())
}
