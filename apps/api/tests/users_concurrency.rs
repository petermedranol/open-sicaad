//! Concurrencia REAL del CRUD de usuarios (docs/users/03 regla 10): conexiones PostgreSQL independientes y datos
//! CONFIRMADOS, en una base aparte (`open_sicaad_conc_users`) que se reconstruye al empezar. Quitar el
//! `FOR UPDATE` de la fila del objetivo (`users::lock`, usada por `accounts::prepare`, el job de invitación y la
//! aceptación) hace fallar estas pruebas: ver la nota "verificado sin el bloqueo" en la spec 03.
mod common;

use app::auth::accounts::{Actor, Outcome};
use app::auth::{seed, users};
use app::jobs::SendInvitation;
use app::users::{Failure, commands, input, invitation};
use common::*;
use laravel::testing::prelude::*;

const ROUNDS: usize = 6;

fn conc_url() -> Option<String> {
    let base = std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .ok()?;
    let (head, _) = base.rsplit_once('/')?;
    Some(format!("{head}/open_sicaad_conc_users"))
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
        ("FRONTEND_URL", "http://localhost:8100"),
        ("CAPTCHA_DRIVER", "none"),
        ("AUTH_IP_ALLOWLIST", ""),
        ("PASSWORD_CHECK_PWNED", "false"),
        ("ACCOUNTS_LOCK_TIMEOUT_MS", "4000"),
    ]);
    if let Some(url) = conc_url() {
        builder = builder.with_env("DATABASE_URL", url);
    }
    builder.create()
}

/// IP distinta por petición: el límite por IP del endpoint público no es lo que se prueba.
fn ip() -> [u8; 4] {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    [198, 19, (n / 250) as u8, (n % 250) as u8 + 1]
}

async fn wipe() -> laravel::Result<()> {
    laravel::db::query!("DELETE FROM audit_logs").statement().await?;
    laravel::db::query!("DELETE FROM auth_events").statement().await?;
    laravel::db::query!("DELETE FROM password_reset_tokens")
        .statement()
        .await?;
    laravel::db::query!("DELETE FROM users").statement().await?;
    laravel::db::query!("DELETE FROM campuses").statement().await?;
    laravel::db::query!("DELETE FROM institutions").statement().await?;
    Ok(())
}

fn by(id: i64) -> Actor<'static> {
    Actor::trusted(id)
}

fn raw(name: Option<&str>, email: Option<&str>) -> input::Raw {
    input::Raw {
        name: name.map(str::to_owned),
        email: email.map(str::to_owned),
        ..Default::default()
    }
}

/// Usuario invitado (sin contraseña, `invited_at`) del plantel A.
async fn invited(email: &str) -> laravel::Result<i64> {
    let id = campus_user(email, "reader", 0).await?;
    laravel::db::query!("UPDATE users SET password = NULL, invited_at = now() WHERE id = {id}")
        .update()
        .await?;
    Ok(id)
}

async fn tokens() -> laravel::Result<Vec<String>> {
    laravel::db::query!("SELECT email FROM password_reset_tokens ORDER BY email")
        .select_as::<String>()
        .await
}

/// Regla 10: dos aceptaciones simultáneas del MISMO token -> exactamente una gana.
async fn accepting_an_invitation_twice_only_works_once(app: &Application) -> laravel::Result<()> {
    for round in 0..ROUNDS {
        wipe().await?;
        let email = format!("inv{round}@example.org");
        invited(&email).await?;
        invitation::store_token(&email, "token-de-prueba").await?;
        let post = |password: &'static str| {
            let email = email.clone();
            async move {
                app.post("/api/auth/accept-invitation")
                    .with_ip(ip())
                    .json(json!({ "token": "token-de-prueba", "email": email, "password": password, "password_confirmation": password }))
                    .await
                    .status()
                    .as_u16()
            }
        };
        let (a, b) = tokio::join!(post("Primera-clave-2026"), post("Segunda-clave-2026"));
        let mut statuses = [a, b];
        statuses.sort_unstable();
        assert_eq!(statuses, [200, 422], "ronda {round}");
        let accepted = laravel::db::query!("SELECT count(*) FROM audit_logs WHERE action = 'invitation_accepted'")
            .scalar::<i64>()
            .await?
            .unwrap();
        assert_eq!(accepted, 1, "ronda {round}: una sola aceptación auditada");
        // La contraseña definida es la de quien ganó, y la otra no sirve.
        let winner = if a == 200 {
            "Primera-clave-2026"
        } else {
            "Segunda-clave-2026"
        };
        let loser = if a == 200 {
            "Segunda-clave-2026"
        } else {
            "Primera-clave-2026"
        };
        login_from(app, &email, winner, ip()).await.assert_ok();
        login_from(app, &email, loser, ip()).await.assert_status(422);
    }
    Ok(())
}

/// Regla 10: "editar correo vs reenviar invitación". Una transacción retiene la fila, cambia el correo y revoca
/// los tokens; el job de invitación arranca ANTES de que confirme. Con el bloqueo espera y emite el token para el
/// correo NUEVO; sin él leería el viejo y dejaría un token huérfano.
async fn an_email_change_and_a_resend_never_leave_a_stale_token(app: &Application) -> laravel::Result<()> {
    wipe().await?;
    let id = invited("viejo@example.org").await?;
    invitation::store_token("viejo@example.org", "anterior").await?;
    let holder = laravel::db::transaction(async |_| -> laravel::Result<()> {
        users::lock(id).await?;
        laravel::db::query!("UPDATE users SET email = 'nuevo@example.org' WHERE id = {id}")
            .update()
            .await?;
        invitation::revoke_tokens("viejo@example.org").await?;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        Ok(())
    });
    let job = async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        app.job(SendInvitation { user_id: id }).await.assert_succeeded();
    };
    let (held, ()) = tokio::join!(holder, job);
    held?;
    assert_eq!(
        tokens().await?,
        ["nuevo@example.org"],
        "solo el correo vigente tiene token"
    );

    // Mismo choque con el servicio completo, con carreras reales (sin orden forzado).
    for round in 0..ROUNDS {
        wipe().await?;
        let admin_a = campus_user(&format!("a{round}@example.org"), "administrator", 0).await?;
        let admin_b = campus_user(&format!("b{round}@example.org"), "administrator", 0).await?;
        let old = format!("old{round}@example.org");
        let new = format!("new{round}@example.org");
        let id = invited(&old).await?;
        invitation::store_token(&old, "anterior").await?;
        let change = raw(None, Some(&new));
        let (edit, resend) = tokio::join!(
            commands::update(by(admin_a), id, &change),
            commands::resend_invitation(by(admin_b), id),
        );
        assert!(edit?.is_ok(), "ronda {round}");
        assert!(resend?.is_ok(), "ronda {round}");
        assert_eq!(
            tokens().await?,
            std::slice::from_ref(&new),
            "ronda {round}: un único token, para el correo vigente"
        );
    }
    Ok(())
}

/// Regla 10: alcance y jerarquía se revalidan CON la fila bloqueada. Mientras otro administrador traslada al
/// usuario a otro plantel (y retiene su fila), una edición que empezó antes lo encuentra ya fuera de su alcance.
async fn an_edit_that_waits_for_a_transfer_sees_the_new_scope() -> laravel::Result<()> {
    wipe().await?;
    let (_, campus_b) = campus_ids().await;
    let admin = campus_user("adm@example.org", "administrator", 0).await?;
    let target = campus_user("t@example.org", "reader", 0).await?;
    let holder = laravel::db::transaction(async |_| -> laravel::Result<()> {
        users::lock(target).await?;
        laravel::db::query!("UPDATE users SET campus_id = {campus_b} WHERE id = {target}")
            .update()
            .await?;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        Ok(())
    });
    let edit = async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        commands::update(by(admin), target, &raw(Some("Cambio Tardío"), None)).await
    };
    let (held, edit) = tokio::join!(holder, edit);
    held?;
    assert_eq!(
        edit?,
        Err(Failure::Access(Outcome::NotFound)),
        "fuera de alcance al recibir la fila"
    );
    let name = laravel::db::query!("SELECT name FROM users WHERE id = {target}")
        .scalar::<String>()
        .await?
        .unwrap();
    assert_eq!(name, "Usuario de prueba", "la edición no debe haberse aplicado");

    // Y "editar mientras se desactiva": la invitación ya no aplica cuando el reenvío obtiene la fila.
    let pending = invited("p@example.org").await?;
    let holder = laravel::db::transaction(async |_| -> laravel::Result<()> {
        users::lock(pending).await?;
        laravel::db::query!("UPDATE users SET is_active = false WHERE id = {pending}")
            .update()
            .await?;
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        Ok(())
    });
    let resend = async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        commands::resend_invitation(by(admin), pending).await
    };
    let (held, resend) = tokio::join!(holder, resend);
    held?;
    assert_eq!(resend?, Err(Failure::Conflict("invitation_not_pending")));
    Ok(())
}

/// Regla 10: dos administradores editando a la vez. Las escrituras se serializan: el "antes" del segundo cambio
/// auditado es el "después" del primero (sin el bloqueo ambos partirían del valor original).
async fn two_admins_editing_the_same_user_are_serialized() -> laravel::Result<()> {
    for round in 0..ROUNDS {
        wipe().await?;
        let a = campus_user(&format!("a{round}@example.org"), "administrator", 0).await?;
        let b = campus_user(&format!("b{round}@example.org"), "administrator", 0).await?;
        let target = campus_user(&format!("t{round}@example.org"), "reader", 0).await?;
        let (alfa, beta) = (raw(Some("Nombre Alfa"), None), raw(Some("Nombre Beta"), None));
        let (first, second) = tokio::join!(
            commands::update(by(a), target, &alfa),
            commands::update(by(b), target, &beta),
        );
        assert!(first?.is_ok() && second?.is_ok());
        let count =
            laravel::db::query!("SELECT count(*) FROM audit_logs WHERE entity_id = {target} AND action = 'updated'")
                .scalar::<i64>()
                .await?
                .unwrap();
        assert_eq!(count, 2, "ronda {round}");
        let chain = laravel::db::query!(
            "SELECT (SELECT changes->'name'->>1 FROM audit_logs WHERE entity_id = {target} AND action = 'updated' ORDER BY id LIMIT 1) AS first_after, \
                    (SELECT changes->'name'->>0 FROM audit_logs WHERE entity_id = {target} AND action = 'updated' ORDER BY id DESC LIMIT 1) AS second_before"
        )
        .select_one()
        .await?
        .unwrap();
        assert_eq!(
            chain.try_get::<String>("first_after")?,
            chain.try_get::<String>("second_before")?,
            "ronda {round}: el segundo cambio parte del resultado del primero"
        );
    }
    Ok(())
}

/// UNA sola función: la base es compartida y los escenarios corren en orden.
#[laravel::test(app = conc_app)]
async fn users_concurrency(app: Application) -> laravel::Result<()> {
    if conc_url().is_none() {
        eprintln!("sin TEST_DATABASE_URL: se omite la prueba de concurrencia");
        return Ok(());
    }
    app.command("migrate:fresh --force").await.assert_successful();
    let _ = seed::demo_institution().await?;
    accepting_an_invitation_twice_only_works_once(&app).await?;
    an_email_change_and_a_resend_never_leave_a_stale_token(&app).await?;
    an_edit_that_waits_for_a_transfer_sees_the_new_scope().await?;
    two_admins_editing_the_same_user_are_serialized().await?;
    Ok(())
}
