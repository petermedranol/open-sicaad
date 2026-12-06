# Trampas conocidas (cada una costó tiempo)

## Sesión, cookies, CSRF
- Todas las rutas van en el grupo `web` (sesión cifrada + CSRF). El grupo `api` del framework es sin estado y con CORS abierto: **no se usa**. CORS está vacío (`config/cors.rs`).
- `PreventRequestForgery` deja pasar sin token solo `Sec-Fetch-Site: same-origin` (los navegadores lo mandan solo por HTTPS). Por HTTP/curl: `GET /sanctum/csrf-cookie`, decodificar la cookie `XSRF-TOKEN` (url-decode) y mandarla en `X-XSRF-TOKEN`. Angular lo hace con `withXsrfConfiguration`. Sin token → 419.
- El cliente de pruebas se marca same-origin: para probar 419 manda `.header("sec-fetch-site","cross-site")`; para probar el camino del token manda `x-xsrf-token`.
- La cookie de sesión y la XSRF van cifradas (el valor no es el token en claro). La de sesión lleva `Max-Age` (inactividad 120 min).
- `session.regenerate()` conserva datos (¡sesión previa autenticada sigue!); para empezar un desafío 2FA se usa `session.invalidate()`. `Auth::login` ya regenera. No uses `auth.logout()`/`update_password()` del framework: tocan el `remember_token` del proveedor; el guard propio (`AuthUsers` en `auth/users.rs`) lo ignora.
- El proveedor `find` filtra `is_active`: un usuario desactivado deja de resolverse (por eso la red de seguridad en `ensure_user_is_active` compara `auth_version`).
- Un trigger de Postgres (`users_guard_activation`) sube `auth_version` y borra sesiones/desafíos en TODA desactivación/reactivación, incluso por UPDATE directo. No lo dupliques en código.
- La tabla `sessions` del driver `database` ya trae `user_id`, IP y UA: listar/borrar sesiones es SQL directo. El payload va cifrado (`SESSION_ENCRYPT=true`).

## Pruebas
- `refresh_database` solo corre con `APP_ENV=testing` (no con production). Para probar "modo producción" se fija HTTPS + cookie `__Host-` + `Secure` bajo `testing`; el arranque inseguro se prueba con la función pura `boot::check`.
- Las copias de BD necesitan `CREATE DATABASE`: `TEST_DATABASE_URL` usa el rol `postgres` sobre `open_sicaad_test`; el rol de la app no tiene `CREATEDB` a propósito. Las copias NO traen el schema `core` (la migración lo crea).
- `cargo test` se detiene en el primer binario fallido: usa `--no-fail-fast`.
- Cada test corre en una transacción de una conexión → no prueba concurrencia ni `FOR UPDATE` (ver receta 7). Los eventos/jobs despachados dentro esperan al commit.
- Las pruebas paralelas comparten procesos: contadores estáticos, correos y IP repetidos chocan. Usa correos/IP únicos; el límite por IP de login (20/15 min) se acumula por `127.0.0.1`.
- `assert_json` es parcial; `assert_exact_json` es exacto. `app.command("route:list --json -v")` devuelve rutas con sus middleware (base de la prueba de cobertura).

## Autenticación
- El framework no trae SMTP: `mail/mailpit.rs` entrega por la API HTTP de Mailpit; en producción hace falta otro transporte (Resend/SES). `MAIL_MAILER=log` está prohibido fuera de pruebas (`boot.rs` + job de reset): escribiría el enlace con token.
- `hash::check_login` es privado: hash señuelo propio por rondas (`auth/password.rs::verify`): una sola `hash::check` contra el hash real o el señuelo, mismo camino para inexistente, inactivo y contraseña mala. No cortes `&password[..72]` (panic UTF-8); `hash::make` falla si la contraseña pasa de 72 bytes.
- `TrimStrings` y `ConvertEmptyStringsToNull` corren sobre el input: `request.parse()` recibe `""` como `None`. Para cuerpos exactos usa `request.content()`.
- Los fallos de validación del framework hacen redirect a navegadores sin `Accept: application/json`; por eso los handlers parsean con campos `Option` y validan a mano.
- Frenado de login: tabla `login_throttles` (UPSERT atómico, reloj de la app), no `rate_limit`. `rate_limit` es **token bucket** (ráfaga de N y recarga continua): `Limit::per_minute(3)` ≈ 3 en ráfaga y 1 cada 20 s. Úsalo para límites aproximados (forgot-password, acciones sensibles).
- La reserva del intento de 2FA se hace ANTES de verificar (UPSERT atómico); el login con contraseña buena + 2FA pendiente no limpia contadores.
- Anti-replay TOTP y códigos de respaldo: `UPDATE .. WHERE` condicional (`auth/twofactor.rs`), siempre dentro de la transacción con el usuario bloqueado cuando acompañan otro cambio.
- La política de contraseñas es propia (`auth/password.rs::policy_errors`, mínimo 12 + letras + números; HIBP opcional por `PASSWORD_CHECK_PWNED`).

## Entorno / Docker
- `api`, `worker` y `scheduler` comparten binario y volumen de compilación. Si solo recompilas/recreas uno, los otros siguen con el binario viejo (el scheduler falla con ENOENT al lanzar `schedule:run`). Usa **`make api-rebuild`**.
- Orden de arranque: `migrate` (solo Postgres/Valkey) → `api` → `worker`/`scheduler`. La compilación de dev en frío tarda minutos; el healthcheck de `api` tiene `start_period` largo.
- `CARGO_BUILD_BUILD_DIR=/app/target/build` (el valor por defecto del framework cae fuera de los volúmenes y recompilaría todo en cada recreación).
- `TRUSTED_PROXIES` = IP de Caddy (`10.89.77.10`, subred `10.89.77.0/24` fija en `docker-compose.yml`; las 172.x estaban ocupadas en esta máquina). Con otra IP, `request.ip()` y el frenado verían la IP de Caddy; con rangos amplios cualquier contenedor falsificaría `X-Forwarded-For`.
- `APP_ENV=production`: la API no arranca sin `SESSION_COOKIE=__Host-…`, `SESSION_SECURE_COOKIE=true`, `Path=/` y sin Domain (`boot.rs`). Caddy añade `Referrer-Policy: no-referrer` y no registra access log (el token de reset viaja en la URL del front).
- `POST /api/demo/jobs` solo existe con `APP_ENV=local` (humo del laboratorio).
- Imágenes: `rust:1.100.1-bookworm` fijo; la imagen `prod` hace `cargo build --release --locked` y copia `database/`.
- Variables de la API en `docker-compose.yml` (`PASSWORD_CHECK_PWNED`, captcha, etc.): propágalas con `${VAR:-default}`, nunca literales (un literal impide activarlas en despliegue).

## Código
- Un módulo no declarado en `src/lib.rs` se ignora en silencio.
- Una tarea lanzada con `task::spawn` dentro de `db::transaction` no puede consultar la BD (puede sobrevivir a la transacción): espera el trabajo dentro o lánzalo tras el commit.
- `Request` / cuerpos deben ser el ÚLTIMO extractor del handler.
- `#[middleware]` con parámetros: tipos `Clone` (`menu_access(("clave","nivel"))`), parámetros después de `next`.
- `Timestamp::to_string()` da ISO 8601 con `Z` (así se serializan fechas en las respuestas).
- Las respuestas `Json(..).into_response().with_status(n)` fijan el código; `NoContent` es 204.
