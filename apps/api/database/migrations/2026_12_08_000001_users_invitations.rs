//! CRUD de usuarios e invitaciones (docs/users/03):
//! - `users.password` admite NULL (usuario invitado que aún no define contraseña);
//! - `users.invited_at` / `users.invitation_accepted_at`;
//! - `password_reset_tokens.purpose` (`reset` | `invitation`): el mismo token no sirve para el otro flujo;
//! - el correo es único solo entre usuarios NO eliminados (un eliminado libera su correo).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE users ALTER COLUMN password DROP NOT NULL",
        "ALTER TABLE users ADD COLUMN invited_at timestamptz, ADD COLUMN invitation_accepted_at timestamptz",
        "ALTER TABLE password_reset_tokens
            ADD COLUMN purpose text NOT NULL DEFAULT 'reset' CHECK (purpose IN ('reset', 'invitation'))",
        "DROP INDEX users_email_lower_unique",
        "CREATE UNIQUE INDEX users_email_lower_unique ON users (lower(email)) WHERE deleted_at IS NULL",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
