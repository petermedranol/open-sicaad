//! Lectura de usuarios: un solo `SELECT` para la lista y el detalle, y la forma JSON `UserRow` del contrato.

use laravel::db::{self, sqlx::AssertSqlSafe};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::can::{self, Can, Subject};
use crate::auth::access::{AccessContext, Bind, Target};
use crate::http::list::bind_all;

/// Columnas de `UserRow` (más lo necesario para `can`). La lista y el detalle lo comparten.
macro_rules! users_from {
    () => {
        "FROM users u JOIN institutions i ON i.id = u.institution_id LEFT JOIN campuses c ON c.id = u.campus_id"
    };
}
pub const FROM: &str = users_from!();
pub const SELECT: &str = concat!(
    "SELECT u.id, u.name, u.email, u.is_active, u.institution_id, i.short_name AS institution_short_name, \
    u.campus_id, c.code AS campus_code, c.name AS campus_name, u.last_login_at, u.created_at, u.deleted_at, \
    u.invited_at, u.invitation_accepted_at, \
    coalesce((SELECT max(al.priority) FROM menu_user_access mua JOIN access_levels al ON al.id = mua.access_level_id \
              WHERE mua.user_id = u.id), 0) AS max_priority ",
    users_from!()
);

/// Estado derivado (precedencia: eliminado > inactivo > invitado > activo), también como SQL para el filtro.
pub const STATUS_SQL: &str = "(CASE WHEN u.deleted_at IS NOT NULL THEN 'deleted' WHEN NOT u.is_active THEN 'inactive' \
    WHEN u.invited_at IS NOT NULL AND u.invitation_accepted_at IS NULL THEN 'invited' ELSE 'active' END)";

#[derive(Debug, Clone)]
pub struct UserRecord {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub is_active: bool,
    pub institution_id: i64,
    pub institution_short_name: String,
    pub campus_id: Option<i64>,
    pub campus_code: Option<String>,
    pub campus_name: Option<String>,
    pub last_login_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    pub invited_at: Option<Timestamp>,
    pub invitation_accepted_at: Option<Timestamp>,
    pub max_priority: i32,
}

impl UserRecord {
    pub fn from_row(row: &db::AnyRow) -> laravel::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            email: row.try_get("email")?,
            is_active: row.try_get("is_active")?,
            institution_id: row.try_get("institution_id")?,
            institution_short_name: row.try_get("institution_short_name")?,
            campus_id: row.try_get("campus_id")?,
            campus_code: row.try_get("campus_code")?,
            campus_name: row.try_get("campus_name")?,
            last_login_at: row.try_get("last_login_at")?,
            created_at: row.try_get("created_at")?,
            deleted_at: row.try_get("deleted_at")?,
            invited_at: row.try_get("invited_at")?,
            invitation_accepted_at: row.try_get("invitation_accepted_at")?,
            max_priority: row.try_get("max_priority")?,
        })
    }

    pub fn invitation_pending(&self) -> bool {
        self.invited_at.is_some() && self.invitation_accepted_at.is_none()
    }

    pub fn status(&self) -> &'static str {
        if self.deleted_at.is_some() {
            "deleted"
        } else if !self.is_active {
            "inactive"
        } else if self.invitation_pending() {
            "invited"
        } else {
            "active"
        }
    }

    pub fn subject(&self) -> Subject {
        Subject {
            target: Target {
                id: self.id,
                institution_id: self.institution_id,
                campus_id: self.campus_id,
                max_priority: self.max_priority,
            },
            is_active: self.is_active,
            deleted: self.deleted_at.is_some(),
            invitation_pending: self.invitation_pending(),
        }
    }

    pub fn can(&self, actor: &AccessContext) -> Can {
        can::compute(actor, &self.subject())
    }

    /// `UserRow` del contrato HTTP.
    pub fn json(&self, actor: &AccessContext) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "email": self.email,
            "is_active": self.is_active,
            "status": self.status(),
            "institution": { "id": self.institution_id, "short_name": self.institution_short_name },
            "campus": self.campus_id.map(|id| json!({ "id": id, "code": self.campus_code, "name": self.campus_name })),
            "last_login_at": self.last_login_at.map(|at| at.to_string()),
            "created_at": self.created_at.to_string(),
            "can": self.can(actor),
        })
    }
}

/// Usuario por id (también eliminado). NO aplica alcance: el llamador decide con `can`/`Scope`.
pub async fn fetch(id: i64) -> laravel::Result<Option<UserRecord>> {
    let query = db::default_connection()?.query(AssertSqlSafe(format!("{SELECT} WHERE u.id = $1")));
    let row = bind_all(query, &[Bind::Int(id)]).select_one().await?;
    row.as_ref().map(UserRecord::from_row).transpose()
}
