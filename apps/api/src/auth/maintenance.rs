//! Tareas periódicas de mantenimiento.

use laravel::db;

use super::throttle::{now_secs, ts};
use crate::config;

/// Limpia contadores de frenado vencidos y tokens de restablecimiento caducados.
pub async fn prune() -> laravel::Result<()> {
    let cfg = config::auth_security();
    let throttle_cutoff = ts(now_secs() - 2 * 24 * 3600);
    let reset_cutoff = ts(now_secs() - cfg.reset_ttl_minutes * 60);
    let now = ts(now_secs());
    db::query!("DELETE FROM login_throttles WHERE last_failure_at < {throttle_cutoff} AND (locked_until IS NULL OR locked_until < {now})")
        .delete()
        .await?;
    let invitation_cutoff = ts(now_secs() - cfg.invitation_ttl_hours * 3600);
    db::query!(
        "DELETE FROM password_reset_tokens \
         WHERE (purpose = 'reset' AND created_at < {reset_cutoff}) OR (purpose = 'invitation' AND created_at < {invitation_cutoff})"
    )
    .delete()
    .await?;
    db::query!("DELETE FROM two_factor_challenges WHERE expires_at < {now}")
        .delete()
        .await?;
    Ok(())
}
