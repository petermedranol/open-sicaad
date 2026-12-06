# 03 — Addendum: la API pasa a Laravel Rust

Decisión del usuario (2026-12-05): la API se sirve con **Laravel Rust** (`laravel-rust`, beta 0.1, MIT, sobre axum/Tokio). Se retira Laravel PHP del stack. La spec 01 rev. 2 sigue siendo la fuente de verdad de **reglas de seguridad, esquema y contrato HTTP**; este addendum solo cambia el cómo.

## Gate 0 — prueba técnica (antes de implementar el login)
Crear la app en `apps/api` (reemplaza la app PHP; lo que había se descarta) con `laravel-rust` en **versión exacta** (`=0.1.x`) y features `database-postgres`, `redis`. Verificar y anotar en `## Resultado`:
1. Arranca en Docker detrás de Caddy en `/api/*` y `/sanctum`-equivalente para la cookie CSRF; Angular (mismo origen) puede: obtener cookie `XSRF-TOKEN`, hacer POST con `X-XSRF-TOKEN`, recibir cookie de sesión `HttpOnly`. Usar rutas del grupo `web` (con sesión + CSRF), no el grupo `api` (sin estado, CORS abierto).
2. Sesiones: ¿qué drivers hay? Se necesita poder **listar y borrar sesiones por usuario** (spec 01 §22). Si el driver nativo no lo permite, tabla propia `user_sessions` (id público, session id hash, user_id, ip, user_agent, last_activity, auth_version) mantenida por middleware.
3. Colas y cache en Valkey (driver `redis`); el worker y el scheduler son el mismo binario (`queue:work`, scheduler).
4. Rate limiting nativo; recuperación de contraseña nativa (o propia si no cumple §18–19).
5. Montar un handler/router de axum puro o capa tower (para lo que el framework no cubra).
6. Migraciones del framework sobre Postgres 18 (son forward-only: no hay `down`).
Si un punto no se puede, documentar el plan alternativo; solo se detiene todo si (1) falla.

## Ajustes a la spec 01
- **Hash**: bcrypt nativo con `BCRYPT_ROUNDS=12` (reemplaza Argon2id). Hash señuelo también bcrypt 12.
- **2FA**: `totp-rs` (SHA1, 6 dígitos, 30 s, ±1 paso) + QR SVG (`qrcode` crate). Mismas reglas §12–17.
- **"Recordarme"** del framework: desactivado (D15).
- **Migraciones y modelos**: con el schema builder/ORM de Laravel Rust; SQL crudo solo donde haga falta (p. ej. los `UPDATE … WHERE` atómicos de §15–16).
- **Pruebas**: `#[laravel::test]` + pruebas HTTP. Cada regla numerada de la spec 01 conserva su prueba. `RouteAccessCoverageTest` sobre la lista de rutas del framework (`route:list` o API equivalente).
- **apps/core** (axum puro) se queda tal cual por ahora; se fusionará con la API en otra fase.
- Contenedores: `api` (servidor), `worker` (`queue:work`), `scheduler`, `migrate` (one-shot) con la misma imagen `open-sicaad/api`. Se eliminan la imagen PHP, php-fpm y `infra/php`. Caddy pasa `/api/*` y la ruta de cookie CSRF por `reverse_proxy` a `api`.
- MinIO, Mailpit, Postgres y Valkey sin cambios.

## Resultado

Implementado el 2026-12-05/06 en `apps/api` (Laravel Rust, Rust 1.100.1 en Docker, Postgres 18.7, Valkey 8). Todo corre en contenedores; la imagen no necesita Node, PHP ni composer.

### Gate 0 — resultado
Versión del framework: **`laravel-rust =0.2.0`** (features `minijinja`, `database-postgres`, `redis`; sin `inertia`). El addendum decía `=0.1.x`, pero crates.io ya publica 0.2.0 (2026-12-04, también `rust-version = 1.99`) y las docs empaquetadas corresponden a esa versión; se fijó exacta. El esqueleto se obtuvo con `laravel new --rust` en un contenedor y se le quitó todo el frontend Inertia/React.

| # | Punto | Resultado |
|---|---|---|
| 1 | Detrás de Caddy, cookie CSRF, POST con `X-XSRF-TOKEN`, cookie de sesión `HttpOnly` | **Cumple.** Rutas del grupo `web` bajo `/api` y `GET /sanctum/csrf-cookie` (204). El middleware `PreventRequestForgery` pone `XSRF-TOKEN` (legible por JS, cifrada) en toda respuesta web; el POST sin token da 419 y con `X-XSRF-TOKEN` pasa (curl y Playwright reales). Cookie de sesión `HttpOnly; SameSite=Lax; Path=/`, sin `Domain`. Detalle: el framework acepta sin token las peticiones con `Sec-Fetch-Site: same-origin` (solo HTTPS); por HTTP/curl exige el token. CORS desactivado (sin rutas CORS). |
| 2 | Drivers de sesión; listar/borrar por usuario | **Cumple sin tabla propia.** Drivers: `database`, `redis`, `file`, `cookie`, `memory`. El `database` escribe `user_id`, `ip_address`, `user_agent` y `last_activity` en `sessions`, así que se listan/borran con SQL directo (`DELETE … WHERE user_id = … AND id <> actual`). El id público es HMAC del id real. `user_sessions` no hizo falta. El payload va cifrado (`SESSION_ENCRYPT=true`). |
| 3 | Colas y cache en Valkey; worker y scheduler = mismo binario | **Cumple.** `QUEUE_CONNECTION=redis`, `CACHE_STORE=redis`; `queue:work redis` y `schedule:work` son subcomandos del binario `open-sicaad-api` (contenedores `worker`, `scheduler`). El job de humo (`DemoPing`) llega al servicio `core` por pub/sub (`make smoke` OK). |
| 4 | Rate limiting y recuperación nativos | **Rate limiting: cumple** (`rate_limit::attempt`, token bucket). **Recuperación nativa: no se usó**: guarda tokens en cache y no permite el `SELECT … FOR UPDATE`, el borrado de sesiones y la versión de credenciales de §19; se implementó propia (`password_reset_tokens` con hash SHA-256). |
| 5 | Router axum puro / capa tower | **API presente, no ejercitada.** `Application::into_router()` y `laravel::http::layer(..)` existen; no hizo falta montar nada fuera del framework. |
| 6 | Migraciones sobre Postgres 18 | **Cumple.** Forward-only, 8 migraciones; DDL en SQL por la FK compuesta y los índices `lower(email)`. Las BD de prueba son copias (`refresh_database`); la migración de `core.demo_events` crea el schema si falta. |

### Qué se construyó
- **Contenedores** (`docker-compose.yml`, imagen `open-sicaad/api` de `infra/api/Dockerfile`, targets `dev`/`prod`, `rust:1.100.1-bookworm`): `api`, `worker`, `scheduler`, `migrate`. Se eliminó `infra/php`. Caddy: `/api/*` y `/sanctum/*` a `api:8000`, `Referrer-Policy: no-referrer` global, sin access log. `Makefile`: `artisan`, `migrate`, `test-api`, `build-prod` ahora usan la API Rust; `scripts/smoke.sh` pide la cookie CSRF antes del POST.
- **Código** (`apps/api/src`): `auth/` (audit, throttle, captcha, twofactor, sessions, access, users, password, seed, maintenance, crypto), `http/handlers` (auth, me, two_factor, admin, system), `http/middleware` (`ensure_authenticated`, `ensure_user_is_active`, `ensure_session_is_current`, `ensure_two_factor_satisfied`, `menu_access`), `jobs` (`SendPasswordReset`, `DemoPing`), `mail` (transporte Mailpit + correo de reset), `console` (`open-sicaad:create-admin`, `open-sicaad:seed-demo`, tarea horaria de limpieza), `config/auth_security.rs`.
- **Migraciones**: cache, jobs, sessions (macros del framework) y `institutions/campuses`, `users` (+ `two_factor_recovery_codes`, `password_reset_tokens`), `access_levels/user_roles/menus/menu_user_access`, `auth_events/login_throttles`, `core.demo_events`.
- **Contrato**: igual que la spec 01. Formas que fija `apps/web/src/app/core/models/api.ts`: `access_level {key,name}`, `institution {id,name,short_name,slug}`, `campus {id,code,name}`, sesiones `{id, ip, browser, last_activity, is_current}`.

### Reglas de la spec 01 → prueba
66 pruebas en `apps/api/tests` (`login`, `throttle`, `two_factor`, `password_reset`, `sessions`, `access`, `audit`, `preferences`, `concurrency`, `route_access_coverage`).

| Regla | Prueba (archivo) |
|---|---|
| 1 driver `database` | `sessions_live_in_the_database_driver` (login) |
| 2 CSRF en todo `/api` | `csrf_cookie_is_served_and_a_token_is_required_from_cross_site` (login); `route_access_coverage` exige `StartSession`+`PreventRequestForgery` en cada ruta |
| 3 atributos de cookie | `production_cookie_is_host_prefixed_secure_httponly_lax` (login) |
| 4 regenerar/invalidar, 120 min | `login_regenerates_the_session_and_logout_invalidates_it`, `session_lifetime_is_120_minutes` |
| 5 sin "Recordarme" | `there_is_no_remember_me` |
| 6 normalizar correo | `emails_are_normalized_before_anything_else` |
| 7 ramas idénticas y `Hash::check` en todas | `every_failed_branch_has_the_same_status_and_body_and_checks_the_hash` |
| 8 bcrypt y política | `passwords_use_bcrypt_and_follow_the_policy`, `pwned_passwords_are_rejected_when_the_check_is_enabled` |
| 9 frenado | `per_ip_hard_block_…`, `per_ip_second_tier_…`, `account_plus_ip_…`, `account_level_never_blocks_…`, `account_pressure_requires_captcha_…`, `allowlisted_ips_…` (throttle) |
| 10 forgot-password 3/min y 20/h | `forgot_password_is_never_blocked_by_login_failures_but_has_its_own_limits` |
| 11 captcha | `captcha_is_checked_before_credentials_on_login_and_forgot_password` |
| 12 enrolamiento | `enrollment_needs_a_recent_password_confirmation_…`, `confirming_closes_the_other_sessions_…` |
| 13 reemplazo/baja/regeneración | `replacing_disabling_and_regenerating_…` |
| 14 desafío | `login_requires_the_challenge_…`, `the_challenge_expires_after_five_minutes`, `five_failed_attempts_per_user_…`, `reset_invalidates_a_pending_two_factor_challenge` |
| 15 anti-replay | `a_repeated_totp_code_is_rejected_by_the_atomic_anti_replay` |
| 16 códigos de respaldo | `recovery_codes_work_once_and_are_audited_without_the_code` |
| 17 super_admin | `super_admin_without_two_factor_…`, `super_admin_with_two_factor_needs_it_in_the_current_session` |
| 18–19 reset | `forgot_password_answers_identically_…`, `only_active_users_get_a_link_…`, `reset_changes_the_password_once_…`, `invalid_user_invalid_token_and_expired_token_…`, `two_concurrent_resets_only_one_wins` |
| 20 Referrer / log | Cabecera en Caddy (verificada con curl); Caddy no tiene access log activo |
| 21 inactivos | `inactive_users_are_rejected_…`, `deactivation_by_a_plain_update_…` |
| 22 sesiones | `sessions_list_uses_public_ids_…`, `closing_all_other_sessions_…`, `changing_the_password_keeps_…`, `a_session_with_a_stale_auth_version_…` |
| 23 `menu.access` | `menu_access_denies_by_default_…`, `menu_access_denies_super_admin_when_the_menu_is_inactive_or_missing` |
| 24 `assertCampus` | `campus_scope_and_assert_campus`, `a_user_must_belong_to_the_campus_institution` |
| 25 cobertura de rutas | `every_api_route_is_classified_and_carries_its_middleware` (usa `route:list --json -v`) |
| 26 auditoría | `every_event_is_recorded_without_sensitive_values`, `real_flows_leave_audit_rows_without_passwords` |

### Comandos y resultados
- `make test-api` (equivale a `DATABASE_URL=$TEST_DATABASE_URL cargo test`): **66 pasan, 0 fallan** (corridas repetidas estables); `cargo clippy --all-targets` y `cargo fmt` sin avisos.
- `make smoke`: OK (health con `core:ok`, job → Valkey → core).
- `docker build --target prod`: compila (`open-sicaad/api:prod`).
- curl de punta a punta vía `localhost:8100`: csrf (204) → login (200) → `me` (200) → `me/sessions` → logout (204) → `me` (401); login sin token XSRF → 419. Flujo 2FA con `admin@example.org`: login sin 2FA → `verify` 403 `two_factor_required` → `enable` sin confirmar 423 → confirmar contraseña → enable → confirm con TOTP (códigos de respaldo) → `verify` 204 → logout → login `two_factor_required` → `me` 401 → código repetido 422 → código del paso siguiente 200 → código de respaldo 200 → mismo código 422. Correo de reset recibido en Mailpit con enlace al front.
- `make e2e E2E_MODE=real` (Playwright contra Caddy): 11 pasan, 3 fallan. Los 3 usan datos del mock (`twofa@example.org` con códigos fijos y el token `valid-token`), que una API real no puede reproducir. Para la corrida se crearon `ana@example.org` y `super@example.org` con la contraseña del mock y se borraron después.

### Desviaciones
1. Versión `=0.2.0` en vez de `=0.1.x` (ver Gate 0).
2. **Hash señuelo**: `hash::check_login` del framework no es público; el señuelo es un `hash::make` con las rondas configuradas (mismo coste). La prueba de #7 cuenta las verificaciones por rama (no mide tiempos).
3. **#3 en pruebas**: `refresh_database` solo corre con `APP_ENV=testing`, así que el "modo producción" de la prueba es URL HTTPS + `SESSION_COOKIE=__Host-…` + `SESSION_SECURE_COOKIE=true`.
4. **Correo**: el framework no trae SMTP; transporte propio hacia la API HTTP de Mailpit (`/api/v1/send`). En producción hay que escribir otro transporte (o usar Resend/SES).
5. **Rate limit de forgot-password**: es token bucket del framework (3 en ráfaga y 1 cada 20 s; 20 en ráfaga y 1 cada 3 min), no ventana fija exacta.
6. **Recuperación de contraseña propia** (ver Gate 0 #4); el correo se envía desde el job `SendPasswordReset`, que se encola siempre (exista o no la cuenta) y genera el token dentro del worker.
7. **Presión por cuenta**: ≥10 fallos en 15 min con ≥2 IP distintas; demora 1, 2, 4 s con tope 5 s (en pruebas, unidad 5 ms).
8. **Auditoría**: un solo evento `AuthEventOccurred` con un listener y lista blanca por tipo de evento (no un listener por evento); fallos de auditoría se registran pero no tumban la petición.
9. **Logo de marca**: se sirve del disco `local` (`storage/app/private/branding/`), no de S3 (feature `s3` apagada); `Cache-Control: private` en vez de público porque la respuesta del grupo web lleva cookies. Sin subida de logo en esta fase.
10. **Datos de lab**: los usuarios demo se crean con el comando `open-sicaad:seed-demo` (imprime contraseñas generadas); el seeder `DatabaseSeeder` solo carga niveles, menús e institución demo.
11. **Pruebas con superusuario**: las copias de BD de `refresh_database` necesitan `CREATE DATABASE`; `TEST_DATABASE_URL` usa el rol `postgres` sobre `open_sicaad_test`. El rol de la app sigue sin `CREATEDB`.
12. `POST /api/demo/jobs` existe solo con `APP_ENV=local` (humo del laboratorio) y está en la lista pública de la prueba de cobertura.
13. Rutas extra, protegidas con `menu.access:settings.security,administrator`: `GET /api/admin/auth-events` y `GET /api/admin/users/{id}` (recurso de ejemplo para #24).
14. `PUT /api/me/password`, `DELETE /api/me/sessions` y operaciones de 2FA tienen un límite adicional de 10/min por usuario (no estaba en la spec).

### Riesgos
- Framework beta (0.x): cambios incompatibles entre versiones; versión fijada exacta.
- Compilación en dev: el primer arranque tarda varios minutos. `api`, `worker` y `scheduler` comparten binario: tras cambiar código usa `make api-rebuild` (recompila una vez, migra y recrea los tres juntos); si solo se recrea uno, los otros siguen con el binario viejo (el scheduler falla con ENOENT).
- `TRUSTED_PROXIES` por defecto es la IP fija de Caddy (`10.89.77.10` en `open-sicaad-net`, subred `10.89.77.0/24`); en producción hay que poner la IP real del proxy, o el frenado por IP vería la IP de Caddy.
- Cuenta+IP: un atacante con la IP de la víctima (NAT compartido) puede frenar esa pareja 15 min (inherente a D16).
- Deshabilitar el 2FA de un super_admin es posible (con contraseña + código); queda limitado a rutas de perfil hasta reenrolar.

### No verificado
- Concurrencia con varias instancias de la API (las pruebas de concurrencia usan conexiones independientes dentro de un solo proceso).
- Servir un logo real, captcha real (Turnstile/hCaptcha) y HIBP real (solo con `client::fake`).
- Cookie `__Host-` y `Secure` en un navegador sobre HTTPS real; despliegue de producción.
- Tiempos de respuesta entre ramas del login (solo se verifica que se hashea en todas).

## Correcciones tras la revisión de Codex (2026-12-06)
Aceptados todos los hallazgos de backend y compose. Pruebas: **66 pasan** (51 antes), clippy y fmt limpios, `make smoke` OK.

| # | Corrección |
|---|---|
| 1 | `PUT /api/me/password`: transacción con `SELECT … FOR UPDATE` sobre `users` que revalida activo, `auth_version` y hash verificado antes de escribir (si cambió → 401). |
| 2 | Desafío 2FA: el intento se reserva con un UPSERT atómico ANTES de verificar (el 6.º se rechaza e invalida el desafío). El login con contraseña correcta y 2FA pendiente ya no limpia contadores: se limpian en `complete_login`. |
| 3 | Confirmar, reemplazar, deshabilitar y regenerar 2FA, y el consumo de códigos: una transacción con la fila bloqueada y revalidada (`lock_current`) que agrupa consumo + cambio + `auth_version` + revocación de sesiones/desafíos + códigos de respaldo completos. |
| 4 | Hash señuelo precomputado (por rondas) y una única `hash::check` para inexistente, inactivo y contraseña mala; sin cortar la contraseña (el panic UTF-8 desaparece). Prueba con Unicode en el límite de 72 bytes. |
| 5 | Desafíos en la tabla `two_factor_challenges` (`id` aleatorio en la sesión). Se bloquea la fila y se borra al aceptar el código, en la misma transacción: un desafío solo emite una sesión. |
| 6 | Un login que exige 2FA invalida la sesión previa (`session.invalidate()`) antes de crear el desafío. |
| 7 | Trigger `users_guard_activation` (migración 000006): TODA desactivación o reactivación, también un UPDATE directo, incrementa `auth_version`, borra sesiones y desafíos y audita `user_deactivated`. `users::deactivate` es un UPDATE dentro de una transacción (pasa el actor con `set_config`). `EnsureUserIsActive` rechaza (y audita) una sesión con `auth_version` distinta. |
| 8 | `reset-password`: límite propio por IP (10/min, 60/h); el token (SHA-256, tiempo constante) y su vigencia se comprueban ANTES de política y bcrypt; la transacción revalida bajo `FOR UPDATE` y borra también los desafíos. |
| 9 | Arranque (`boot::check_current`): con `APP_ENV=production` la API se niega a arrancar si la cookie no es `__Host-`, `Secure`, `Path=/` y sin `Domain`. Compose: Caddy con IP fija (`10.89.77.10`) y `TRUSTED_PROXIES` solo con esa IP (comprobado: un contenedor interno que manda `X-Forwarded-For` queda con su propia IP). |
| 10 | Compose: `migrate` depende solo de Postgres/Valkey; `api`, `worker` y `scheduler` esperan `migrate` completado y `worker`/`scheduler` también `api` sano. `make api-rebuild` recompila una vez, migra y recrea los tres juntos. |
| 11 | El arranque se niega a usar el transporte `log` fuera de pruebas y el job de reset lo rechaza; en el laboratorio el mailer es Mailpit. |
| 12 | `route_access_coverage`: lista `self` explícita (método + URI), sin reglas por prefijo; HEAD solo si su GET está clasificado; "clasificada pero no registrada" también falla. Los permisos de menú/nivel se prueban por HTTP. |
| 13 | `tests/concurrency.rs`: base aparte (`open_sicaad_conc`), conexiones independientes y datos confirmados; 6 rondas de TOTP replay, código de respaldo, mismo desafío con dos códigos, resets concurrentes, cambio de contraseña vs reset, 10 intentos 2FA simultáneos y confirmar 2FA vs reset. **Verificado una vez que fallan sin la protección:** sin `FOR UPDATE` falla "mismo desafío" (`[200, 200]`); con anti-replay no atómico falla "replay TOTP" (`[200, 200]`); con el intento reservado después de verificar falla "intentos 2FA" (`(10, 0)` en vez de `(5, 5)`); cambio de contraseña sin revalidar falla "cambio vs reset". |
| 14 | Compose: `PASSWORD_CHECK_PWNED: ${PASSWORD_CHECK_PWNED:-false}`. |
| 15 | `GET /api/admin/users/{id}` de otro plantel → 404 (`assert_campus` aborta con 404). |
| 16 | `two_factor_recovery_used` se audita en login, reemplazo, baja y regeneración (sin el código); probado. |
| 17 | La demora del frenado por cuenta se prueba aislada (`account_pressure`: 1x, 2x, 4x y tope) y con tiempos (contraseña buena y mala ≥ demora, cuenta sin presión rápida). |

### Preferencias de usuario (servidor)
- Migración `user_preferences` (`user_id` PK/FK, `preferences jsonb not null default '{}'`, `updated_at`).
- `GET /api/me/preferences` → `{ preferences, updated_at | null }`. `PUT /api/me/preferences { preferences }` → `{ updated_at }` (ISO 8601 UTC); reemplaza el objeto completo. 422 si no es un objeto, supera 16 KB serializado, profundidad > 5 o alguna clave > 64 caracteres.
- Rutas `self` (solo el propio usuario; funcionan durante el enrolamiento 2FA obligatorio de super_admin) y están en la lista explícita de `route_access_coverage`.
- Pruebas (`tests/preferences.rs`): vacío, ida y vuelta con reemplazo, límites 422, aislamiento entre usuarios, 401 sin sesión, 419 sin CSRF, super_admin sin 2FA.

### e2e real
`make e2e-real` ejecuta `open-sicaad:seed-e2e` (solo `APP_ENV=local`; recrea `ana@`, `twofa@` con el código de respaldo `AAAA-BBBB-CCCC` y `super@example.org` con `Password12345`, y el token de reset `valid-token`) y luego Playwright. Con esos fixtures pasan el login con 2FA y el reset. El resto de fallos viene de la propia suite: el test de reset **cambia la contraseña de `ana@`** y los siguientes (que siguen entrando con `Password12345`, en paralelo o en orden) fallan; y el de enrolar 2FA teclea `123456`, que solo acepta el mock. Con `--workers=1` pasan 9 de 20; para que pasen todos la suite debe usar un usuario propio en el test de reset y calcular el TOTP real al enrolar (o re-sembrar entre tests).
