//! `LoginThrottleService` (spec 01 #9): frenado de login sin bloquear cuentas ajenas.
//!
//! - Por IP: bloqueo duro escalonado (429).
//! - Por cuenta+IP: bloqueo duro solo para esa pareja.
//! - Por cuenta (global): nunca bloquea; captcha (si hay driver) y demora progresiva.
//!
//! El estado vive en `login_throttles`; todas las ventanas usan el reloj de la aplicación
//! (`laravel::now`), así que las pruebas pueden avanzar el tiempo.

use std::net::IpAddr;

use laravel::db;
use laravel::time::Timestamp;

use super::crypto::hmac_hex;
use crate::config::{self, AuthSecurity};

pub fn now_secs() -> i64 {
    laravel::now().timestamp().as_second()
}

pub fn ts(secs: i64) -> Timestamp {
    Timestamp::from_second(secs).expect("timestamp in range")
}

fn account_key(email: &str) -> String {
    hmac_hex("throttle-account", email)
}

fn pair_key(email: &str, ip: &str) -> String {
    format!("{}:{}", account_key(email), hmac_hex("throttle-ip", ip))
}

/// Resultado de registrar un fallo en un contador.
pub struct Hit {
    pub failures: i64,
    pub newly_locked: bool,
}

/// Cuenta un fallo en una ventana fija; si llega a `max` bloquea `lock_secs` (0 = nunca bloquea).
async fn hit(scope: &str, key: &str, window_secs: i64, max: i64, lock_secs: i64) -> laravel::Result<Hit> {
    let now_s = now_secs();
    let (now, cutoff) = (ts(now_s), ts(now_s - window_secs));

    let failures = db::query!(
        "INSERT INTO login_throttles (scope, key, failures, window_started_at, last_failure_at) \
         VALUES ({scope}, {key}, 1, {now}, {now}) \
         ON CONFLICT (scope, key) DO UPDATE SET \
           failures = CASE WHEN login_throttles.window_started_at <= {cutoff} THEN 1 ELSE login_throttles.failures + 1 END, \
           locked_until = CASE WHEN login_throttles.window_started_at <= {cutoff} \
                                AND (login_throttles.locked_until IS NULL OR login_throttles.locked_until <= {now}) \
                               THEN NULL ELSE login_throttles.locked_until END, \
           window_started_at = CASE WHEN login_throttles.window_started_at <= {cutoff} THEN {now} \
                                    ELSE login_throttles.window_started_at END, \
           last_failure_at = {now} \
         RETURNING failures"
    )
    .scalar::<i32>()
    .await?
    .unwrap_or(1) as i64;

    let mut newly_locked = false;
    if lock_secs > 0 && failures >= max {
        let until = ts(now_s + lock_secs);
        let updated = db::query!(
            "UPDATE login_throttles SET locked_until = {until} \
             WHERE scope = {scope} AND key = {key} AND (locked_until IS NULL OR locked_until <= {now})"
        )
        .update()
        .await?;
        newly_locked = updated > 0;
    }

    Ok(Hit { failures, newly_locked })
}

/// Segundos que faltan para que termine el bloqueo de la fila, si lo hay.
async fn locked_for(scope: &str, key: &str) -> laravel::Result<Option<i64>> {
    let now = ts(now_secs());
    let until = db::query!(
        "SELECT locked_until FROM login_throttles WHERE scope = {scope} AND key = {key} AND locked_until > {now}"
    )
    .scalar::<Timestamp>()
    .await?;
    Ok(until.map(|until| (until.as_second() - now_secs()).max(1)))
}

pub fn ip_allowlisted(ip: &str, cfg: &AuthSecurity) -> bool {
    let Ok(ip) = ip.parse::<IpAddr>() else { return false };
    cfg.ip_allowlist
        .iter()
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty())
        .any(|entry| in_cidr(ip, entry))
}

fn in_cidr(ip: IpAddr, entry: &str) -> bool {
    let (net, bits) = match entry.split_once('/') {
        Some((net, bits)) => (net, bits.parse::<u32>().ok()),
        None => (entry, None),
    };
    let Ok(net) = net.parse::<IpAddr>() else { return false };
    match (ip, net) {
        (IpAddr::V4(ip), IpAddr::V4(net)) => {
            let bits = bits.unwrap_or(32).min(32);
            let mask = if bits == 0 { 0 } else { u32::MAX << (32 - bits) };
            u32::from(ip) & mask == u32::from(net) & mask
        }
        (IpAddr::V6(ip), IpAddr::V6(net)) => {
            let bits = bits.unwrap_or(128).min(128);
            let mask = if bits == 0 { 0 } else { u128::MAX << (128 - bits) };
            u128::from(ip) & mask == u128::from(net) & mask
        }
        _ => false,
    }
}

/// Segundos de espera si la IP está bloqueada (429); `None` si puede intentar.
pub async fn ip_block(ip: &str) -> laravel::Result<Option<i64>> {
    let cfg = config::auth_security();
    if ip_allowlisted(ip, &cfg) {
        return Ok(None);
    }
    let key = hmac_hex("throttle-ip", ip);
    let short = locked_for("ip", &format!("short:{key}")).await?;
    let long = locked_for("ip", &format!("long:{key}")).await?;
    Ok(short.into_iter().chain(long).max())
}

pub async fn pair_locked(email: &str, ip: &str) -> laravel::Result<bool> {
    Ok(locked_for("account_ip", &pair_key(email, ip)).await?.is_some())
}

/// Presión sobre la cuenta (global): nunca bloquea, solo captcha y demora.
pub struct Pressure {
    pub active: bool,
    pub delay_ms: u64,
}

pub async fn account_pressure(email: &str) -> laravel::Result<Pressure> {
    let cfg = config::auth_security();
    let acct = account_key(email);
    let cutoff = ts(now_secs() - cfg.account_window_min * 60);

    let failures = db::query!(
        "SELECT failures FROM login_throttles WHERE scope = 'account' AND key = {acct} AND window_started_at > {cutoff}"
    )
    .scalar::<i32>()
    .await?
    .unwrap_or(0) as i64;
    if failures < cfg.account_pressure_failures {
        return Ok(Pressure {
            active: false,
            delay_ms: 0,
        });
    }

    let like = format!("{acct}:%");
    let ips = db::query!("SELECT COUNT(*) FROM login_throttles WHERE scope = 'account_ip' AND key LIKE {like} AND last_failure_at > {cutoff}")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    if ips < 2 {
        return Ok(Pressure {
            active: false,
            delay_ms: 0,
        });
    }

    // 1 s, 2 s, 4 s... con tope (por defecto 5 s), igual con contraseña buena o mala.
    let steps = (failures - cfg.account_pressure_failures).clamp(0, 20) as u32;
    let delay = (cfg.account_delay_unit_ms.max(0) as u64)
        .saturating_mul(1u64 << steps)
        .min(cfg.account_delay_cap_ms.max(0) as u64);
    Ok(Pressure {
        active: true,
        delay_ms: delay,
    })
}

/// Un bloqueo recién creado, para auditarlo.
pub struct Lockout {
    pub scope: &'static str,
    pub minutes: i64,
}

/// Registra un login fallido en los tres contadores.
pub async fn record_failure(email: &str, ip: &str) -> laravel::Result<Vec<Lockout>> {
    let cfg = config::auth_security();
    let mut lockouts = Vec::new();

    if !ip_allowlisted(ip, &cfg) {
        let key = hmac_hex("throttle-ip", ip);
        let short = hit(
            "ip",
            &format!("short:{key}"),
            cfg.ip_short_window_min * 60,
            cfg.ip_short_max,
            cfg.ip_short_lock_min * 60,
        )
        .await?;
        if short.newly_locked {
            lockouts.push(Lockout {
                scope: "ip",
                minutes: cfg.ip_short_lock_min,
            });
        }
        let long = hit(
            "ip",
            &format!("long:{key}"),
            cfg.ip_long_window_min * 60,
            cfg.ip_long_max,
            cfg.ip_long_lock_min * 60,
        )
        .await?;
        if long.newly_locked {
            lockouts.push(Lockout {
                scope: "ip",
                minutes: cfg.ip_long_lock_min,
            });
        }
    }

    let pair = hit(
        "account_ip",
        &pair_key(email, ip),
        cfg.pair_window_min * 60,
        cfg.pair_max,
        cfg.pair_lock_min * 60,
    )
    .await?;
    if pair.newly_locked {
        lockouts.push(Lockout {
            scope: "account_ip",
            minutes: cfg.pair_lock_min,
        });
    }

    hit("account", &account_key(email), cfg.account_window_min * 60, i64::MAX, 0).await?;

    Ok(lockouts)
}

/// Un login correcto limpia `account_ip` (todas las IP de la cuenta) y `account`.
pub async fn clear_success(email: &str) -> laravel::Result<()> {
    let acct = account_key(email);
    let like = format!("{acct}:%");
    db::query!("DELETE FROM login_throttles WHERE (scope = 'account' AND key = {acct}) OR (scope = 'account_ip' AND key LIKE {like})")
        .delete()
        .await?;
    Ok(())
}

// Intentos del desafío 2FA, por usuario (no por sesión).

fn challenge_key(user_id: i64) -> String {
    format!("twofactor:{user_id}")
}

/// Reserva un intento del desafío de forma atómica ANTES de verificar el código; devuelve cuántos
/// intentos lleva el usuario en la ventana (incluido este).
pub async fn challenge_reserve(user_id: i64) -> laravel::Result<i64> {
    let cfg = config::auth_security();
    Ok(hit(
        "account",
        &challenge_key(user_id),
        cfg.challenge_window_min * 60,
        i64::MAX,
        0,
    )
    .await?
    .failures)
}

pub async fn challenge_clear(user_id: i64) -> laravel::Result<()> {
    let key = challenge_key(user_id);
    db::query!("DELETE FROM login_throttles WHERE scope = 'account' AND key = {key}")
        .delete()
        .await?;
    Ok(())
}

/// El fallo del desafío cuenta también como fallo de cuenta+IP (spec 01 #14).
pub async fn count_pair_failure(email: &str, ip: &str) -> laravel::Result<()> {
    let cfg = config::auth_security();
    hit(
        "account_ip",
        &pair_key(email, ip),
        cfg.pair_window_min * 60,
        cfg.pair_max,
        cfg.pair_lock_min * 60,
    )
    .await?;
    Ok(())
}
