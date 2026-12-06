mod common;

use app::auth::audit::{self, AuthEventKind, Ctx};
use common::*;
use laravel::testing::prelude::*;

// Regla 26: auditoría sin secretos.

#[laravel::test]
async fn every_event_is_recorded_without_sensitive_values(_app: Application) -> laravel::Result<()> {
    let secrets = [
        "Sup3r-Secreta-Clave",
        "tok-abcdef-123456",
        "JBSWY3DPEHPK3PXP",
        "654321",
        "abcde-fghij",
        "cuerpo-completo-de-la-peticion",
    ];
    let ctx = Ctx {
        ip: Some("203.0.113.9".into()),
        user_agent: Some("agente".into()),
    };
    for kind in AuthEventKind::ALL {
        // Meta hostil: todas las claves posibles, incluidas las que nunca deberían aceptarse.
        let meta = json!({
            "password": secrets[0], "token": secrets[1], "secret": secrets[2], "code": secrets[3],
            "recovery_code": secrets[4], "body": secrets[5], "reason": "invalid_code", "scope": "ip",
            "locked_minutes": 15, "method": "totp", "driver": "turnstile", "two_factor": true, "actor_id": 7,
            "anidado": { "password": secrets[0] },
        });
        audit::record(kind, None, Some("a@example.org"), &ctx, meta).await;
    }
    let rows = laravel::db::query!("SELECT event, meta::text AS meta, user_agent FROM auth_events")
        .select()
        .await?;
    assert_eq!(rows.len(), AuthEventKind::ALL.len(), "un registro por evento");
    for row in rows {
        let (event, meta): (String, String) = (row.try_get("event")?, row.try_get("meta")?);
        for secret in secrets {
            assert!(!meta.contains(secret), "{event} guardó un valor sensible: {meta}");
        }
        // Solo claves de la lista blanca del evento.
        let allowed: Vec<_> = AuthEventKind::ALL
            .iter()
            .find(|k| k.as_str() == event)
            .unwrap()
            .allowed_meta()
            .to_vec();
        for key in serde_json::from_str::<serde_json::Value>(&meta)?
            .as_object()
            .unwrap()
            .keys()
        {
            assert!(
                allowed.contains(&key.as_str()),
                "{event}: clave fuera de la lista blanca: {key}"
            );
        }
    }
    Ok(())
}

#[laravel::test]
async fn real_flows_leave_audit_rows_without_passwords(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;
    login(&app, "a@example.org", "mala-contraseña-1").await;
    let session = signed_in(&app, "a@example.org").await;
    app.post("/api/auth/logout")
        .with_cookies_from(&session)
        .await
        .assert_no_content();
    assert_eq!(audit_count("login_failed").await, 1);
    assert_eq!(audit_count("login_succeeded").await, 1);
    assert_eq!(audit_count("logout").await, 1);
    let all = laravel::db::query!("SELECT string_agg(meta::text || coalesce(user_agent, '') || coalesce(email_normalized, ''), ' ') FROM auth_events")
        .scalar::<String>()
        .await?
        .unwrap();
    assert!(!all.contains(PASSWORD) && !all.contains("mala-contraseña-1"));
    Ok(())
}
