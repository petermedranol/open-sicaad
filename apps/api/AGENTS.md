# API de Open SICAAD (Laravel Rust)

API JSON sobre Laravel Rust (`laravel-rust`, versión exacta fijada en `Cargo.toml`). No hay frontend aquí: la interfaz es solo Angular (`apps/web`). No se usa Inertia, React, Node ni Vite.

## Estructura

- `src/app.rs`: configuración de la aplicación (migraciones, guard de sesión, rutas, middleware).
- `src/routes/web.rs`: todas las rutas, en el grupo `web` (sesión + CSRF), con prefijo `/api` (y `/sanctum/csrf-cookie`). No se usa el grupo `api` (sin estado).
- `src/http/handlers/`, `src/http/middleware/`: handlers y middleware.
- `database/migrations/`: migraciones (solo hacia adelante).
- `tests/`: pruebas con `#[laravel::test]`.

## Comandos (todo en Docker, desde la raíz del repo)

- `make test-api`: pruebas. `make migrate`, `make artisan ARGS="route:list"`.
- Documentación del framework: `.agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh`.

## Convenciones

- Consulta la documentación instalada; no asumas APIs de Laravel PHP.
- Código en inglés; mensajes al usuario en español.
- Las reglas de seguridad están en `docs/auth/01-spec-backend-auth.md` y `docs/auth/03-addendum-laravel-rust.md`.
