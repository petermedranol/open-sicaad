use laravel::config::app::Environment;
use laravel::console::{Console, command};
use laravel::db;

use crate::auth::accounts;
use crate::auth::crypto::sha256_hex;
use crate::auth::seed::{self, NewUser};
use crate::auth::throttle::{now_secs, ts};
use crate::auth::twofactor;

const PASSWORD: &str = "Password12345";

/// Fixtures de laboratorio para `make e2e-real` (Playwright contra la API real). Solo con APP_ENV=local (o testing).
/// Nunca borra ni modifica a un usuario con `platform_admin` (omite ese fixture); toca concesiones bajo `lock_admin`.
/// Recrea de cero: ana (administrator en dashboard, settings y settings.security, con token de reset
/// `valid-token`; sin 2FA obligatorio), twofa (reader con 2FA y el código de respaldo `AAAA-BBBB-CCCC`) y
/// super (super_admin en settings.users y settings.accesses; 2FA obligatorio, sin enrolar); contraseña `Password12345`.
#[command("open-sicaad:seed-e2e")]
pub async fn seed_e2e(console: &mut Console) -> laravel::Result<()> {
    if !matches!(laravel::config().app.env, Environment::Local | Environment::Testing) {
        console.error("open-sicaad:seed-e2e solo corre con APP_ENV=local.");
        return Err(laravel::abort_with(500, "solo para laboratorio"));
    }
    seed::reference_data().await?;
    // Toca concesiones: transacción con el bloqueo de la administración efectiva y tiempos límite.
    let notes = db::transaction(async |_| -> laravel::Result<Vec<String>> {
        accounts::begin_guarded().await?;
        run().await
    })
    .await?;
    for note in notes {
        console.info(note);
    }
    console.success("fixtures e2e listos: ana@, twofa@, super@example.org (Password12345), token valid-token");
    Ok(())
}

/// ¿El correo es de un usuario con `platform_admin`? Esas cuentas NUNCA se borran ni se modifican.
async fn is_platform_admin(email: &str) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT 1 FROM users u JOIN menu_user_access mua ON mua.user_id = u.id \
         JOIN access_levels al ON al.id = mua.access_level_id \
         WHERE lower(u.email) = {email} AND al.key = 'platform_admin' LIMIT 1"
    )
    .select_one()
    .await?
    .is_some())
}

async fn run() -> laravel::Result<Vec<String>> {
    let mut notes = Vec::new();
    let (institution, campus, _) = seed::demo_institution().await?;
    let mut skipped = Vec::new();
    for email in ["ana@example.org", "twofa@example.org", "super@example.org"] {
        if is_platform_admin(email).await? {
            notes.push(format!("{email} es platform_admin: no se toca (el fixture se omite)."));
            skipped.push(email);
        } else {
            db::query!("DELETE FROM users WHERE lower(email) = {email}")
                .delete()
                .await?;
        }
    }
    db::query!("DELETE FROM login_throttles").delete().await?;
    db::query!("DELETE FROM password_reset_tokens WHERE email = 'ana@example.org'")
        .delete()
        .await?;
    if !skipped.contains(&"ana@example.org") {
        let ana = seed::create_user(NewUser {
            email: "ana@example.org",
            name: "Ana Gómez Rivera",
            password: PASSWORD,
            institution_id: institution,
            campus_id: Some(campus),
        })
        .await?;
        for menu in ["dashboard", "settings", "settings.security"] {
            seed::grant(ana, menu, "administrator").await?;
        }
    }
    if !skipped.contains(&"super@example.org") {
        let super_id = seed::create_user(NewUser {
            email: "super@example.org",
            name: "Super Mock",
            password: PASSWORD,
            institution_id: institution,
            campus_id: None,
        })
        .await?;
        for menu in ["dashboard", "settings", "settings.users", "settings.accesses"] {
            seed::grant(super_id, menu, "super_admin").await?;
        }
    }
    if !skipped.contains(&"twofa@example.org") {
        let twofa = seed::create_user(NewUser {
            email: "twofa@example.org",
            name: "Dos Pasos",
            password: PASSWORD,
            institution_id: institution,
            campus_id: Some(campus),
        })
        .await?;
        seed::grant(twofa, "dashboard", "reader").await?;
        let (secret, _) = twofactor::new_secret("twofa@example.org")?;
        let (encrypted, now) = (twofactor::encrypt_secret(&secret)?, ts(now_secs()));
        db::query!(
            "UPDATE users SET two_factor_secret = {encrypted}, two_factor_confirmed_at = {now} WHERE id = {twofa}"
        )
        .update()
        .await?;
        twofactor::store_recovery_codes(twofa, &["AAAA-BBBB-CCCC".to_owned()]).await?;
    }
    if !skipped.contains(&"ana@example.org") {
        let (hash, now) = (sha256_hex("valid-token"), ts(now_secs()));
        db::query!(
            "INSERT INTO password_reset_tokens (email, token_hash, created_at) VALUES ('ana@example.org', {hash}, {now})"
        )
        .insert()
        .await?;
    }
    Ok(notes)
}
