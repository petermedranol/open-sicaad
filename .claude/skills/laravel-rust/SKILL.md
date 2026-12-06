---
name: laravel-rust
description: Usar para CUALQUIER cambio en apps/api de Open SICAAD (API en Laravel Rust 0.2.0, Rust 1.100.1, Postgres 18, Valkey): rutas, handlers, middleware, migraciones, jobs, correo, comandos de consola, config, pruebas HTTP y de concurrencia, autenticación/2FA/sesiones/acceso. Evita releer laravel.com/rust/docs; el framework salió en 2026-12 y no está en el entrenamiento del modelo.
---

# Laravel Rust en `apps/api`

Framework: crate `laravel-rust` fijado **exacto** `=0.2.0` (`apps/api/Cargo.toml`) con features `minijinja`, `database-postgres`, `redis` (sin `inertia`). Es beta 0.x: puede romper entre versiones; no subir sin leer `UPGRADE`. Rust 1.100.1 (`infra/api/Dockerfile`; el framework exige >= 1.99). La API es **solo JSON**: sin Inertia/React/Node. El frontend es Angular (`apps/web`).

Las reglas de seguridad y el contrato HTTP son fuente de verdad en `docs/auth/01-spec-backend-auth.md` y `docs/auth/03-addendum-laravel-rust.md` (sección "Resultado" y "Correcciones tras la revisión de Codex"). Léelas antes de tocar autenticación.

## Docs del framework (solo si esto no basta; antes mira [references/framework-api.md](references/framework-api.md), la tabla de APIs usadas con su ejemplo en el repo)
Las docs de la versión instalada vienen dentro del crate (no hace falta la web). `docker compose exec -T api sh .agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh` imprime la ruta (`/usr/local/cargo/registry/src/*/laravel-rust-0.2.0/docs`); el código fuente está al lado. Prefiere `grep` en ese código a releer capítulos enteros.

## Dónde va cada cosa (`apps/api`)
| Qué | Dónde (ejemplo canónico) |
|---|---|
| Configuración de la app, guard, middleware global, arranque | `src/app.rs` |
| Rutas (TODAS en el grupo `web`, prefijo `/api`) | `src/routes/web.rs` (no hay grupo `api`: es sin estado y con CORS abierto) |
| Handlers por recurso | `src/http/handlers/{auth,me,two_factor,admin,system}.rs` |
| Middleware | `src/http/middleware/mod.rs` |
| Respuestas JSON comunes | `src/http/support.rs` |
| Lógica de dominio (funciones SQL, sin repositorios) | `src/auth/*.rs` |
| Migraciones | `database/migrations/` (+ `src/app.rs` ya las registra) |
| Jobs | `src/jobs/` (ej. `send_password_reset.rs`) |
| Correo | `src/mail/` (mailable + transporte Mailpit) |
| Comandos de consola | `src/console/` (ej. `create_admin.rs`; schedule en `console/mod.rs`) |
| Config propia | `src/config/auth_security.rs` (`#[derive(Section)]`, env con `#[env("X", default=..)]`) |
| Fail-fast de arranque | `src/boot.rs` |
| Pruebas | `tests/*.rs`, helpers en `tests/common/mod.rs`, entorno en `src/testing.rs` |

Cada módulo nuevo se declara en `src/lib.rs` (si no, Rust lo ignora sin avisar). Jobs, comandos, listeners y `#[config::section]` se descubren solos por atributo.

## Recetas (detalle y rutas de ejemplo en [references/recipes.md](references/recipes.md))
1. **Nueva ruta**: handler en `http/handlers/`, registrarla en `routes/web.rs` dentro del grupo correcto (`authenticated()` = self, `protected()` = +2FA, `menu_access((clave, nivel))`), y **añadirla a la lista explícita** de `tests/route_access_coverage.rs` (PUBLIC / SELF / PROTECTED). Si no, la prueba falla a propósito.
2. **Datos**: SQL con `db::query!` + `#[derive(db::FromRow)]` (no se usa `#[model]`; `AuthUser` en `auth/users.rs` es el patrón).
3. **Migración**: archivo nuevo con `pub async fn migrate(tx: &mut AnyTransaction<'_>)`; solo hacia adelante, nunca editar una ya desplegada. SQL crudo para FK compuestas, índices `lower()`, triggers, `inet`/`jsonb` (ver migraciones 000002/000006).
4. **Job**: `#[derive(Queueable, Serialize, Deserialize)]` + `#[job]`; `dispatch().await`; cola Valkey; el worker es el mismo binario.
5. **Comando**: `#[command("open-sicaad:...")]` en `src/console/`.
6. **Pruebas**: `#[laravel::test]` + `tests/common`; concurrencia real con el patrón de `tests/concurrency.rs`.
7. **Transacción con bloqueo**: `db::transaction(async |_| { users::lock_current(..) ... })` (ver `http/handlers/two_factor.rs`).

## Trampas (resumen; explicación en [references/pitfalls.md](references/pitfalls.md))
- Sesión + CSRF: por HTTP/curl hay que mandar `X-XSRF-TOKEN` (cookie `XSRF-TOKEN`, leer de `GET /sanctum/csrf-cookie`); solo `Sec-Fetch-Site: same-origin` (HTTPS) lo exime. El cliente de pruebas se marca same-origin: para probar 419 manda `sec-fetch-site: cross-site`.
- `refresh_database` solo corre con `APP_ENV=testing`; las pruebas crean copias de BD → `TEST_DATABASE_URL` con rol que puede `CREATE DATABASE`.
- Validación del framework redirige a navegadores sin `Accept: JSON`: aquí se parsea a mano (`request.parse()` con campos `Option`) y se responde con `support::*`.
- El framework no trae SMTP: transporte propio a la API HTTP de Mailpit (`mail/mailpit.rs`); `MAIL_MAILER=log` está prohibido fuera de pruebas (escribiría el token de reset).
- `hash::check_login` no es público: hash señuelo propio (`auth/password.rs`); bcrypt trunca a 72 bytes y `hash::make` falla por encima.
- `api`, `worker` y `scheduler` comparten binario: tras cambiar código usar `make api-rebuild`.
- `TRUSTED_PROXIES` = IP fija de Caddy (`10.89.77.10`); `request.ip()` y el frenado dependen de ello.
- `APP_ENV=production` exige cookie `__Host-` + `Secure` o la API no arranca.
- `rate_limit` es token bucket (ráfaga + recarga), no ventana fija: para ventanas exactas usa `login_throttles` (`auth/throttle.rs`).
- Dentro de `db::transaction` cualquier `db::query!` (aunque no use `tx`) participa; las pruebas normales corren en UNA transacción de una conexión: no sirven para probar concurrencia.

## Acceso por niveles, auditoría, listas y trucos
Todo CRUD reutiliza `AccessContext`/`Scope`/`can_manage`, `accounts::*` (+ `lock_admin`), `audit::record` y `ListQuery`; la clasificación de rutas lleva menú+nivel. Detalle, ejemplos y trucos del framework (`#[laravel::once]`, SQL dinámico, migraciones sobre esquema anterior, `booted`, límites de `route:list`): [references/access-and-crud.md](references/access-and-crud.md).

## Comandos del día a día
`make up` · `make test-api` · `make artisan ARGS="route:list"` · `make migrate` · `make api-rebuild` · `make smoke` · `make e2e-real` (fixtures + Playwright). Dentro del contenedor: `docker compose exec -T api cargo fmt` / `cargo clippy --all-targets` / `DATABASE_URL="$TEST_DATABASE_URL" cargo test --no-fail-fast`. Todo en Docker; nada de cargo en el host.

## Convenciones
- Código y nombres en inglés; mensajes al usuario en español. Sin envoltura `{success,data}` en auth: el contrato son exactamente las formas de la spec 01 (errores `{message}` o `{message, errors:{campo:[..]}}`, 422 genérico `Credenciales inválidas`, 429 con `Retry-After`, 423 `password_confirmation_required`, 403 `two_factor_required`, 410 `challenge_expired`).
- Objeto de otro plantel → **404**, no 403 (`auth/access.rs::assert_campus`). Acceso por menú: rechazar por defecto.
- Auditoría: solo `audit::record(AuthEventKind, ...)`; el `meta` pasa por lista blanca por evento (`allowed_meta`); nunca contraseñas, tokens, secretos ni códigos.
- Toda mutación de credenciales/2FA: transacción + fila de usuario bloqueada y revalidada (`users::lock_current`) + `auth_version` incrementada + otras sesiones borradas.
- Pruebas: cada regla de seguridad con su prueba; si tocas autenticación, corre toda la suite y `tests/concurrency.rs`.
