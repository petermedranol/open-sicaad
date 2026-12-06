use laravel::config;
use laravel::config::cors::{Allowed, Cors};

/// Sin CORS: el front es del mismo origen (Caddy). Ninguna ruta responde a orígenes cruzados.
#[config::section]
fn cors() -> Cors {
    Cors {
        paths: Vec::new(),
        methods: Allowed::Any,
        origins: Allowed::only(Vec::<String>::new()),
        origin_patterns: Vec::new(),
        headers: Allowed::Any,
        exposed_headers: Vec::new(),
        max_age: None,
        credentials: false,
    }
}
