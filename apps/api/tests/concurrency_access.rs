//! Pruebas de concurrencia REALES del modelo de acceso (reglas 19, 20 y 23): conexiones PostgreSQL
//! independientes y datos CONFIRMADOS, en una base aparte (`open_sicaad_conc_access`) que se reconstruye al
//! empezar. Si se quita el bloqueo consultivo (`accounts::lock_admin`, `bootstrap::BOOTSTRAP_LOCK`) o la
//! transacción, estas pruebas fallan.
mod common;

use app::audit::{self, Record};
use app::auth::accounts::{self, Actor, Outcome};
use app::auth::bootstrap::{self, Bootstrap, FailAt};
use app::auth::seed::{grant, grant_all};
use common::*;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const ROUNDS: usize = 6;

fn conc_url() -> Option<String> {
    let base = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .ok()?;
    let (head, _) = base.rsplit_once('/')?;
    Some(format!("{head}/open_sicaad_conc_access"))
}

fn conc_app() -> Application {
    let mut builder = app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("APP_ENV", "testing"),
        ("BCRYPT_ROUNDS", "6"),
        ("CACHE_STORE", "memory"),
        ("MAIL_MAILER", "log"),
        ("QUEUE_CONNECTION", "sync"),
        ("SESSION_DRIVER", "database"),
        ("SESSION_COOKIE", "open-sicaad-session"),
        ("SESSION_SECURE_COOKIE", "false"),
        ("CAPTCHA_DRIVER", "none"),
        // Tiempos límite cortos para poder probar el 503 sin esperar 5 s.
        ("ACCOUNTS_LOCK_TIMEOUT_MS", "1000"),
    ]);
    if let Some(url) = conc_url() {
        builder = builder.with_env("DATABASE_URL", url);
    }
    builder.create()
}

fn by(id: i64) -> Actor<'static> {
    Actor::trusted(id)
}

/// Deja la base sin usuarios, instituciones ni auditoría (los niveles y menús vienen de las migraciones).
async fn wipe() -> laravel::Result<()> {
    laravel::db::query!("DELETE FROM audit_logs").statement().await?;
    laravel::db::query!("DELETE FROM auth_events").statement().await?;
    laravel::db::query!("DELETE FROM users").statement().await?;
    laravel::db::query!("DELETE FROM campuses").statement().await?;
    laravel::db::query!("DELETE FROM institutions").statement().await?;
    Ok(())
}

async fn effective_admins() -> laravel::Result<i64> {
    accounts::effective_admins_left(None, None).await
}

/// Cuántos resultados hay de cada tipo.
fn tally(outcomes: &[Outcome], wanted: Outcome) -> usize {
    outcomes.iter().filter(|o| **o == wanted).count()
}

/// Regla 19.
async fn the_last_effective_platform_admin_survives_concurrent_operations() -> laravel::Result<()> {
    for round in 0..ROUNDS {
        for scenario in 0..3 {
            wipe().await?;
            // `operator` y `operator2` (actores DISTINTOS, para que las filas de actor no serialicen por sí solas
            // las operaciones: lo que serializa es el bloqueo consultivo) pueden operar sobre administradores
            // (platform_admin en users y accesses) pero NO son administración efectiva (les falta
            // platform.institutions); `a` y `b` son los dos únicos efectivos.
            let operator = bare(&format!("op{round}{scenario}@example.org"), None).await?;
            let operator2 = bare(&format!("op2{round}{scenario}@example.org"), None).await?;
            for id in [operator, operator2] {
                grant(id, "settings.users", "platform_admin").await?;
                grant(id, "settings.accesses", "platform_admin").await?;
            }
            let a = bare(&format!("a{round}{scenario}@example.org"), None).await?;
            let b = bare(&format!("b{round}{scenario}@example.org"), None).await?;
            grant_all(a, "platform_admin").await?;
            grant_all(b, "platform_admin").await?;
            assert_eq!(effective_admins().await?, 2);

            let (first, second) = match scenario {
                // Desactivar a uno y al otro a la vez (cuentas y actores distintos).
                0 => tokio::join!(
                    accounts::set_active(by(operator), a, false),
                    accounts::set_active(by(operator2), b, false)
                ),
                // Eliminar a uno mientras se desactiva al otro.
                1 => tokio::join!(
                    accounts::soft_delete(by(operator), a),
                    accounts::set_active(by(operator2), b, false)
                ),
                // Quitar a cada uno la concesión de accesos (cuentas y actores distintos).
                _ => tokio::join!(
                    accounts::revoke_grant(by(operator), a, "settings.accesses"),
                    accounts::revoke_grant(by(operator2), b, "settings.accesses"),
                ),
            };
            let outcomes = [first?, second?];
            assert_eq!(
                tally(&outcomes, Outcome::Done),
                1,
                "ronda {round} escenario {scenario}: exactamente una debe ganar, no ambas: {outcomes:?}"
            );
            assert_eq!(
                effective_admins().await?,
                1,
                "ronda {round} escenario {scenario}: debe quedar una administración efectiva"
            );
        }
    }
    Ok(())
}

/// Reglas 18 y revisión Codex #1: el actor se bloquea y revalida DENTRO de la transacción. Otra transacción
/// retiene la fila del actor, cambia sus permisos/credenciales y confirma mientras la operación espera: al
/// recibir la fila, la operación ve lo nuevo y falla (sin el bloqueo de la fila del actor leería lo viejo).
async fn the_actor_is_revalidated_after_locking_and_loses_races(app: &Application) -> laravel::Result<()> {
    use app::auth::users;
    let _ = app;
    for round in 0..3 {
        for scenario in 0..3 {
            wipe().await?;
            let actor = campus_user(&format!("act{round}{scenario}@example.org"), "administrator", 0).await?;
            let target = campus_user(&format!("tar{round}{scenario}@example.org"), "reader", 0).await?;
            let version = users::find(actor).await?.unwrap().auth_version;
            // Sesión del actor: versión de credenciales vigente y SIN 2FA superado.
            let session_actor = Actor {
                id: actor,
                ip: None,
                auth_version: Some(version),
                two_factor_passed: false,
            };

            // La otra transacción: bloquea al actor, lo cambia y tarda en confirmar.
            let holder = laravel::db::transaction(async |_| -> laravel::Result<()> {
                users::lock(actor).await?;
                match scenario {
                    // Lo degradan a reader.
                    0 => {
                        laravel::db::query!(
                            "UPDATE menu_user_access SET access_level_id = (SELECT id FROM access_levels WHERE key = 'reader') WHERE user_id = {actor}"
                        )
                        .update()
                        .await?;
                    }
                    // Le cambian las credenciales (otra versión de sesión).
                    1 => {
                        users::bump_auth_version(actor).await?;
                    }
                    // Adquiere una concesión que le EXIGE 2FA (super_admin en un menú) y no lo ha superado.
                    _ => {
                        grant(actor, "dashboard", "super_admin").await?;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                Ok(())
            });
            let operation = async {
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                match scenario {
                    1 | 2 => accounts::set_active(session_actor, target, false).await,
                    _ => accounts::set_active(Actor::trusted(actor), target, false).await,
                }
            };
            let (held, outcome) = tokio::join!(holder, operation);
            held?;
            assert_eq!(
                outcome?,
                Outcome::Forbidden,
                "ronda {round} escenario {scenario}: la operación debe ver el cambio ya confirmado"
            );
            let active = laravel::db::query!("SELECT is_active FROM users WHERE id = {target}")
                .scalar::<bool>()
                .await?;
            assert_eq!(active, Some(true), "el objetivo no debe haberse tocado");
        }
    }
    Ok(())
}

/// Revisión Codex #8: esperas acotadas. Una transacción retiene la fila de X; la operación sobre X vence a
/// `lock_timeout` y devuelve `Busy` (503) liberando el bloqueo global, y una operación sobre una cuenta
/// independiente no queda esperando indefinidamente.
async fn lock_waits_are_bounded_and_retryable() -> laravel::Result<()> {
    use app::auth::users;
    wipe().await?;
    let operator = bare("op@example.org", None).await?;
    grant(operator, "settings.users", "platform_admin").await?;
    let x = campus_user("x@example.org", "reader", 0).await?;
    let y = campus_user("y@example.org", "reader", 0).await?;
    let started = std::time::Instant::now();
    let holder = laravel::db::transaction(async |_| -> laravel::Result<()> {
        users::lock(x).await?;
        tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
        Ok(())
    });
    let blocked = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        accounts::set_active(Actor::trusted(operator), x, false).await
    };
    let independent = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        accounts::set_active(Actor::trusted(operator), y, false).await
    };
    let (held, blocked, independent) = tokio::join!(holder, blocked, independent);
    held?;
    assert_eq!(blocked?, Outcome::Busy, "sobre la cuenta retenida: 503 reintentable");
    assert_eq!(Outcome::Busy.status(), 503);
    assert_eq!(
        independent?,
        Outcome::Done,
        "una cuenta independiente se atiende al liberarse el bloqueo global"
    );
    assert!(started.elapsed() < std::time::Duration::from_millis(3200));
    let active = laravel::db::query!("SELECT is_active FROM users WHERE id = {x}")
        .scalar::<bool>()
        .await?;
    assert_eq!(active, Some(true));
    // Liberada la fila, la misma operación ya funciona (reintento).
    assert_eq!(
        accounts::set_active(Actor::trusted(operator), x, false).await?,
        Outcome::Done
    );
    Ok(())
}

/// Regla 20.
async fn bootstrap_is_atomic_serialized_and_retryable() -> laravel::Result<()> {
    // Dos arranques a la vez con correos distintos: solo se crea uno (y una sola institución).
    for round in 0..ROUNDS {
        wipe().await?;
        let (email_one, email_two) = (format!("one{round}@example.org"), format!("two{round}@example.org"));
        let (one, two) = tokio::join!(
            bootstrap::create_first_platform_admin(&email_one, "Uno", Some("Colegio Uno")),
            bootstrap::create_first_platform_admin(&email_two, "Dos", Some("Colegio Dos")),
        );
        let results = [one?, two?];
        let created = results
            .iter()
            .filter(|r| matches!(r, Bootstrap::Created { .. }))
            .count();
        let existing = results.iter().filter(|r| **r == Bootstrap::AlreadyExists).count();
        assert_eq!((created, existing), (1, 1), "ronda {round}: {results:?}");
        let admins = laravel::db::query!(
            "SELECT count(DISTINCT mua.user_id) FROM menu_user_access mua JOIN access_levels al ON al.id = mua.access_level_id WHERE al.key = 'platform_admin'"
        )
        .scalar::<i64>()
        .await?;
        assert_eq!(admins, Some(1), "ronda {round}");
        assert_eq!(
            laravel::db::query!("SELECT count(*) FROM institutions")
                .scalar::<i64>()
                .await?,
            Some(1)
        );
    }

    // Fallo a mitad (tras la institución y tras el usuario): se revierte todo y reintentar deja el sistema coherente.
    for fail in [FailAt::AfterInstitution, FailAt::AfterUser] {
        wipe().await?;
        let failed =
            bootstrap::create_first_platform_admin_with("boot@example.org", "Boot", Some("Colegio"), Some(fail)).await;
        assert!(failed.is_err(), "{fail:?}");
        for table in ["institutions", "users", "menu_user_access", "audit_logs"] {
            let sql = format!("SELECT count(*) FROM {table}");
            let rows = laravel::db::default_connection()?
                .query(laravel::db::sqlx::AssertSqlSafe(sql))
                .scalar::<i64>()
                .await?;
            assert_eq!(rows, Some(0), "{fail:?}: {table} debe quedar vacío");
        }
        let retried = bootstrap::create_first_platform_admin("boot@example.org", "Boot", Some("Colegio")).await?;
        assert!(matches!(retried, Bootstrap::Created { .. }), "{fail:?}: {retried:?}");
        assert_eq!(
            laravel::db::query!("SELECT count(*) FROM institutions")
                .scalar::<i64>()
                .await?,
            Some(1)
        );
        assert_eq!(effective_admins().await?, 1);
    }
    Ok(())
}

// Regla 23: el cambio y su auditoría viven y mueren juntos.
async fn the_change_and_its_audit_record_commit_or_roll_back_together() -> laravel::Result<()> {
    wipe().await?;
    let id = bare("t@example.org", None).await?;
    let (institution, name_before) = (
        laravel::db::query!("SELECT institution_id FROM users WHERE id = {id}")
            .scalar::<i64>()
            .await?
            .unwrap(),
        "Usuario de prueba".to_owned(),
    );
    let before = json!({ "name": name_before, "institution_id": institution });
    let after = json!({ "name": "Nuevo", "institution_id": institution });
    let audit_rows = || async {
        laravel::db::query!("SELECT count(*) FROM audit_logs WHERE entity_id = {id}")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap()
    };
    let name = || async {
        laravel::db::query!("SELECT name FROM users WHERE id = {id}")
            .scalar::<String>()
            .await
            .unwrap()
            .unwrap()
    };

    // 1) Si la auditoría falla (campo fuera de la lista), el cambio también se revierte.
    let failed: laravel::Result<()> = laravel::db::transaction(async |_| {
        laravel::db::query!("UPDATE users SET name = 'Nuevo' WHERE id = {id}")
            .update()
            .await?;
        audit::record(Record {
            actor: None,
            entity_type: "user",
            entity_id: id,
            action: "updated",
            before: &before,
            after: &after,
            fields: &["password"],
            meta: Value::Null,
            ip: None,
        })
        .await?;
        Ok(())
    })
    .await;
    assert!(failed.is_err());
    assert_eq!(name().await, name_before, "el cambio debe revertirse con la auditoría");
    assert_eq!(audit_rows().await, 0);

    // 2) Si el cambio falla DESPUÉS de auditar, no queda registro.
    let failed: laravel::Result<()> = laravel::db::transaction(async |_| {
        audit::record(Record {
            actor: None,
            entity_type: "user",
            entity_id: id,
            action: "updated",
            before: &before,
            after: &after,
            fields: &["name"],
            meta: Value::Null,
            ip: None,
        })
        .await?;
        laravel::db::query!("UPDATE users SET institution_id = 999999999 WHERE id = {id}")
            .update()
            .await?; // viola la FK
        Ok(())
    })
    .await;
    assert!(failed.is_err());
    assert_eq!(audit_rows().await, 0, "sin cambio no hay registro");

    // 3) Si todo va bien, se confirman juntos.
    laravel::db::transaction(async |_| -> laravel::Result<()> {
        laravel::db::query!("UPDATE users SET name = 'Nuevo' WHERE id = {id}")
            .update()
            .await?;
        audit::record(Record {
            actor: None,
            entity_type: "user",
            entity_id: id,
            action: "updated",
            before: &before,
            after: &after,
            fields: &["name"],
            meta: Value::Null,
            ip: None,
        })
        .await
    })
    .await?;
    assert_eq!((name().await.as_str(), audit_rows().await), ("Nuevo", 1));
    Ok(())
}

/// UNA sola función: la base es compartida y los escenarios corren en orden (no en paralelo entre tests).
#[laravel::test(app = conc_app)]
async fn access_model_concurrency(app: Application) -> laravel::Result<()> {
    if conc_url().is_none() {
        eprintln!("sin TEST_DATABASE_URL: se omite la prueba de concurrencia");
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    the_last_effective_platform_admin_survives_concurrent_operations().await?;
    the_actor_is_revalidated_after_locking_and_loses_races(&app).await?;
    lock_waits_are_bounded_and_retryable().await?;
    bootstrap_is_atomic_serialized_and_retryable().await?;
    the_change_and_its_audit_record_commit_or_roll_back_together().await?;
    Ok(())
}
