use laravel::config::Section;

/// Parámetros de seguridad de autenticación (equivale a `config/auth_security.php`).
/// Todo sale del entorno; los valores por defecto son los de la spec 01 §9–§14.
#[derive(Debug, Clone, Section)]
pub struct AuthSecurity {
    // Por IP: bloqueo duro escalonado (20 fallos/15 min -> 15 min; 50/60 min -> 60 min).
    #[env("AUTH_IP_SHORT_MAX", default = 20)]
    pub ip_short_max: i64,
    #[env("AUTH_IP_SHORT_WINDOW_MIN", default = 15)]
    pub ip_short_window_min: i64,
    #[env("AUTH_IP_SHORT_LOCK_MIN", default = 15)]
    pub ip_short_lock_min: i64,
    #[env("AUTH_IP_LONG_MAX", default = 50)]
    pub ip_long_max: i64,
    #[env("AUTH_IP_LONG_WINDOW_MIN", default = 60)]
    pub ip_long_window_min: i64,
    #[env("AUTH_IP_LONG_LOCK_MIN", default = 60)]
    pub ip_long_lock_min: i64,

    // Por cuenta+IP: bloqueo duro (5 fallos/15 min -> 15 min).
    #[env("AUTH_PAIR_MAX", default = 5)]
    pub pair_max: i64,
    #[env("AUTH_PAIR_WINDOW_MIN", default = 15)]
    pub pair_window_min: i64,
    #[env("AUTH_PAIR_LOCK_MIN", default = 15)]
    pub pair_lock_min: i64,

    // Por cuenta (global): nunca bloquea; captcha + demora progresiva.
    #[env("AUTH_ACCOUNT_PRESSURE_FAILURES", default = 10)]
    pub account_pressure_failures: i64,
    #[env("AUTH_ACCOUNT_WINDOW_MIN", default = 15)]
    pub account_window_min: i64,
    #[env("AUTH_ACCOUNT_DELAY_UNIT_MS", default = 1000)]
    pub account_delay_unit_ms: i64,
    #[env("AUTH_ACCOUNT_DELAY_CAP_MS", default = 5000)]
    pub account_delay_cap_ms: i64,

    /// IPs/CIDR exentas del frenado por IP.
    #[env("AUTH_IP_ALLOWLIST", separator = ",")]
    pub ip_allowlist: Vec<String>,

    // Desafío 2FA.
    #[env("AUTH_CHALLENGE_TTL_SECONDS", default = 300)]
    pub challenge_ttl_seconds: i64,
    #[env("AUTH_CHALLENGE_MAX_ATTEMPTS", default = 5)]
    pub challenge_max_attempts: i64,
    #[env("AUTH_CHALLENGE_WINDOW_MIN", default = 15)]
    pub challenge_window_min: i64,

    #[env("AUTH_PASSWORD_CONFIRM_MINUTES", default = 15)]
    pub password_confirm_minutes: i64,
    #[env("AUTH_RESET_TTL_MINUTES", default = 60)]
    pub reset_ttl_minutes: i64,
    /// Vigencia del enlace de invitación (spec 03: 72 h).
    #[env("AUTH_INVITATION_TTL_HOURS", default = 72)]
    pub invitation_ttl_hours: i64,

    #[env("CAPTCHA_DRIVER", default = "none")]
    pub captcha_driver: String,
    #[env("CAPTCHA_SITE_KEY")]
    pub captcha_site_key: Option<String>,
    #[env("CAPTCHA_SECRET")]
    pub captcha_secret: Option<String>,

    #[env("PASSWORD_CHECK_PWNED", default = false)]
    pub password_check_pwned: bool,
    #[env("BRANDING_INSTITUTION_SLUG")]
    pub branding_institution_slug: Option<String>,
    #[env("FRONTEND_URL", default = "http://localhost:8100")]
    pub frontend_url: String,
    /// Reglas `nivel:menu|*` de 2FA obligatorio (regla 5; platform_admin siempre lo exige, no es configurable).
    /// Se valida al arrancar (`boot::check_current`).
    #[env(
        "TWO_FACTOR_REQUIRED",
        default = "super_admin:*,administrator:settings.users,administrator:settings.accesses"
    )]
    pub two_factor_required: String,
    /// Tiempos límite locales de las transacciones con bloqueo global o `FOR UPDATE` (`accounts::begin_guarded`).
    #[env("ACCOUNTS_LOCK_TIMEOUT_MS", default = 5000)]
    pub lock_timeout_ms: i64,
    #[env("ACCOUNTS_STATEMENT_TIMEOUT_MS", default = 15000)]
    pub statement_timeout_ms: i64,
    #[env("TRUSTED_PROXIES", separator = ",")]
    pub trusted_proxies: Vec<String>,
}

pub const PASSWORD_MIN: usize = 12;
