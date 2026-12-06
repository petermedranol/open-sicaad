//! Rutas administrativas del menú `settings.security-admin` (regla 14), siempre con el alcance aplicado:
//! eventos de autenticación y consulta de usuario por id (404 fuera del alcance).

use laravel::auth::Auth;
use laravel::db::{self, sqlx::AssertSqlSafe};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::auth::access::{self, Bind};
use crate::auth::{AuthUser, users};

pub const MENU: &str = "settings.security-admin";

/// Últimos eventos de autenticación dentro del alcance del usuario (sin alcance = ninguno).
pub async fn auth_events(auth: Auth<AuthUser>) -> laravel::Result<Json<Value>> {
    let actor = auth.user().await?.or_abort(401)?;
    let scope = access::current(actor.id).await?.scope(MENU);
    let mut binds: Vec<Bind> = Vec::new();
    // Alcance HISTÓRICO: institución y plantel guardados al registrar el evento (no los actuales del usuario).
    let condition = scope.sql("e.institution_id", "e.campus_id", &mut binds);
    let sql = format!(
        "SELECT e.id, e.event, e.email_normalized, e.ip::text AS ip, e.meta::text AS meta, e.created_at::text AS created_at \
         FROM auth_events e \
         WHERE {condition} ORDER BY e.id DESC LIMIT 50"
    );
    let mut query = db::default_connection()?.query(AssertSqlSafe(sql));
    for bind in &binds {
        query = match bind {
            Bind::Int(value) => query.bind(*value),
            Bind::Text(value) => query.bind(value.clone()),
            Bind::Bool(value) => query.bind(*value),
        };
    }
    let rows = query.select().await?;
    let mut events = Vec::new();
    for row in rows {
        events.push(json!({
            "id": row.try_get::<i64>("id")?,
            "event": row.try_get::<String>("event")?,
            "email": row.try_get::<Option<String>>("email_normalized")?,
            "ip": row.try_get::<Option<String>>("ip")?,
            "meta": serde_json::from_str::<Value>(&row.try_get::<String>("meta")?).unwrap_or(Value::Null),
            "created_at": row.try_get::<String>("created_at")?,
        }));
    }
    Ok(Json(Value::Array(events)))
}

/// Usuario por id: objeto por ID, así que se comprueba el alcance (404 si está fuera).
pub async fn show_user(auth: Auth<AuthUser>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let actor = auth.user().await?.or_abort(401)?;
    let scope = access::current(actor.id).await?.scope(MENU);
    let target = users::find(id).await?.or_abort(404)?;
    scope.assert(target.institution_id, target.campus_id)?;
    Ok(Json(json!({
        "id": target.id, "name": target.name, "email": target.email,
        "institution_id": target.institution_id, "campus_id": target.campus_id,
    })))
}
