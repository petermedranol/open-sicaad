# 01 — Spec: backend de autenticación y acceso (Laravel) — rev. 2

Contexto y decisiones: `README.md` de esta carpeta. Proyecto en `apps/api`. Todo en Docker (`make artisan …`, `make test`). Código en inglés; mensajes al usuario en español.

Rev. 2 incorpora la revisión cruzada de Codex (16 hallazgos; ver `README.md` § Revisión de la spec). Cambio principal: **sin Fortify**; endpoints propios y explícitos.

## Paquetes
- `laravel/sanctum` (ya instalado), `pragmarx/google2fa` (TOTP), `bacon/bacon-qr-code` (QR en SVG). Nada más sin justificarlo en `## Resultado`.

## Esquema (migraciones desde cero, Postgres)
| Tabla | Columnas clave |
|---|---|
| `institutions` | id, name, short_name, slug unique, logo_path null (disco s3 privado; PNG/SVG saneado), is_active, timestamps |
| `campuses` | id, institution_id FK, code, name, is_active, timestamps; unique(institution_id, code) |
| `users` | id, institution_id FK null, campus_id FK null, name, email (unique sobre `lower(email)`), password, is_active default true, **auth_version** int default 1, two_factor_secret (cifrado, cast `encrypted`), two_factor_confirmed_at, **two_factor_last_step** bigint null, last_login_at, last_login_ip, password_changed_at, timestamps, soft deletes. **Sin** `remember_token` |
| `two_factor_recovery_codes` | id, user_id FK, code_hash (hash con `Hash::make` o HMAC-SHA256 con APP_KEY), used_at null, created_at |
| `access_levels` | id, key unique (`reader`, `operator`, `administrator`, `super_admin`), name (label es), priority int unique |
| `user_roles` | user_id PK/FK, access_level_id FK — nivel global (super_admin vive aquí) |
| `menus` | id, parent_id FK null, key unique (p. ej. `settings.security`), label, icon, route, sort_order, is_active, timestamps |
| `menu_user_access` | user_id FK, menu_id FK, access_level_id FK, granted_by FK null, timestamps; PK(user_id, menu_id) |
| `auth_events` | id bigint, user_id FK null, email_normalized null, event (enum PHP), ip inet, user_agent text, meta jsonb (solo campos de lista blanca por evento), created_at; índices (user_id, created_at), (event, created_at) |
| `login_throttles` | id, scope (`ip`, `account_ip`, `account`), key, failures int, window_started_at, locked_until null, last_failure_at; unique(scope, key) |
| `sessions` | la de Laravel, en Postgres |
| `password_reset_tokens`, `cache`, `jobs` | las de Laravel |

`users.campus_id` debe pertenecer a `users.institution_id` (validar en servicio; prueba).

**`auth_version`**: se incrementa al cambiar o restablecer la contraseña, habilitar/deshabilitar 2FA, regenerar códigos de respaldo, desactivar al usuario y en "cerrar todas las demás sesiones". Cada sesión guarda el `auth_version` con el que se autenticó; el middleware `EnsureSessionIsCurrent` invalida la sesión si no coincide (salvo la sesión que hizo el cambio, que se re-sella con la versión nueva).

## Reglas de seguridad (criterios de aceptación)

### Sesión y cookies
1. `SESSION_DRIVER=database` (corregir el compose y `.env.example`, hoy dicen `redis`). Valkey solo para cache y colas.
2. `statefulApi()` en `bootstrap/app.php`; sesión y CSRF activos en **todas** las rutas `/api/*`, públicas incluidas. Antes de la primera mutación pública el front pide `GET /sanctum/csrf-cookie`.
3. Cookie de sesión: `HttpOnly`, `SameSite=Lax`, `Path=/`, sin `Domain`. En producción obligatorio `Secure` y nombre con prefijo `__Host-` (`SESSION_SECURE_COOKIE=true`, `SESSION_COOKIE=__Host-open-sicaad-session`); el lab (localhost) puede ir sin `Secure` por env. Prueba que verifique los atributos en modo producción.
4. `regenerate()` al completar el login (tras 2FA si aplica); `invalidate()` + `regenerateToken()` al salir. Lifetime 120 min por inactividad (`SESSION_LIFETIME`).
5. **Sin "Recordarme"** en fase 1: una cookie persistente no se puede revocar por dispositivo sin una tabla de dispositivos; se evaluará en otra fase.

### Login sin enumeración
6. Normalizar el email (trim + minúsculas) **antes** de cualquier límite o consulta.
7. Mismo estado, cuerpo y coste en todas las ramas fallidas (usuario inexistente, inactivo, contraseña mala, cuenta frenada): 422 `{ message: "Credenciales inválidas" }`. Si el usuario no existe o está inactivo, verificar contra un **hash señuelo** Argon2id para igualar el tiempo. Prueba que la diferencia de tiempo media entre ramas sea < 20 % (tolerante a ruido) o, como mínimo, que `Hash::check` se invoca en todas las ramas.
8. Hash **Argon2id**. Política: `Password::min(12)->letters()->numbers()`; `uncompromised()` activable por `PASSWORD_CHECK_PWNED` (default false).

### Frenado sin bloquear cuentas ajenas
9. `LoginThrottleService` (configurable en `config/auth_security.php`):
   - **Por IP**: bloqueo duro escalonado (20 fallos/15 min → 15 min; 50/60 min → 60 min). 429.
   - **Por cuenta+IP**: bloqueo duro (5 fallos/15 min → 15 min) solo para esa pareja. Desde otra IP la víctima entra.
   - **Por cuenta (global)**: **nunca bloquea**. A partir de 10 fallos/15 min desde IPs distintas: exige captcha si hay driver configurado y añade demora progresiva fija (1 s, 2 s, 4 s, tope 5 s) aplicada igual con contraseña buena o mala para no filtrar información.
   - Un login exitoso limpia `account_ip` y `account`.
   - Allowlist de IP (`AUTH_IP_ALLOWLIST`, CIDR) exenta del frenado por IP.
   - La recuperación de contraseña nunca queda bloqueada por fallos de login (vía de titularidad).
10. Rate limit adicional de Laravel: `forgot-password` 3/min por email+IP y 20/h por IP.

### Captcha
11. `CaptchaVerifier` con drivers `none` (default), `turnstile`, `hcaptcha`. Se valida en login (siempre que el driver ≠ none o cuando el frenado por cuenta lo exige) y en `forgot-password`, antes de tocar credenciales.

### 2FA (TOTP propio con google2fa)
12. **Enrolamiento**: `POST /api/me/two-factor/enable` (requiere contraseña confirmada en los últimos 15 min) genera secreto **pendiente** guardado en la sesión actual (no en `users`) y devuelve QR SVG + clave para copiar. `POST /api/me/two-factor/confirm` con un código válido mueve el secreto a `users`, fija `two_factor_confirmed_at`, genera 10 códigos de respaldo (se devuelven **una sola vez**, se guardan hasheados), incrementa `auth_version`, marca la sesión actual como `two_factor_passed_at=now` y cierra las demás sesiones. No existe endpoint para volver a leer la semilla ni los códigos.
13. **Reemplazar o deshabilitar 2FA y regenerar códigos**: exige contraseña **y** un código TOTP vigente (o de respaldo). Incrementa `auth_version`.
14. **Desafío en login**: si el usuario tiene 2FA, `POST /api/auth/login` responde 200 `{ two_factor_required: true }` y guarda en sesión (con `session()->migrate(true)`) `{ user_id, auth_version, expires_at: now+5min }` sin autenticar. `POST /api/auth/two-factor-challenge` con `code` o `recovery_code`: valida caducidad, que `auth_version` siga igual, y consume el desafío (un solo uso, se borra en éxito o al vencer). Límite de 5 intentos **por usuario** (no por sesión) en 15 min; al superarlo se invalida el desafío y cuenta como fallo de cuenta+IP.
15. **Anti-replay TOTP**: período 30 s, ventana ±1 paso. Aceptar solo si `UPDATE users SET two_factor_last_step = :step WHERE id = :id AND (two_factor_last_step IS NULL OR two_factor_last_step < :step)` afecta 1 fila (atómico).
16. **Códigos de respaldo**: consumo atómico (`UPDATE … SET used_at = now() WHERE id = :id AND used_at IS NULL` sobre el que coincide; afecta 1 fila o falla). Evento `two_factor_recovery_used` sin el código.
17. **2FA obligatorio para super_admin**: middleware `EnsureTwoFactorSatisfied`. Si el usuario es super_admin y (no tiene 2FA confirmado **o** la sesión actual no tiene `two_factor_passed_at`) → solo rutas de perfil/2FA/logout/me; lo demás 403 `{ code: "two_factor_required" }`. `GET /api/auth/verify` aplica la misma regla.

### Recuperación de contraseña
18. `POST /api/auth/forgot-password`: siempre 200 con el mismo cuerpo; el correo se **encola** (job) para que la latencia no dependa de si el correo existe. Usuarios inactivos no reciben enlace.
19. `POST /api/auth/reset-password`: en transacción con `SELECT … FOR UPDATE` sobre el usuario y el token: valida, borra el token, cambia la contraseña, incrementa `auth_version`, borra todas las sesiones del usuario y cualquier desafío 2FA pendiente. Respuesta genérica 422 `Enlace inválido o vencido` tanto para usuario como token inválidos. Token vigente 60 min.
20. El enlace apunta a `${FRONTEND_URL}/reset-password?token=…&email=…`; el front lo saca de la URL de inmediato (ver spec 02). Caddy añade `Referrer-Policy: no-referrer` a todo el sitio y no registra query strings de `/reset-password` en el access log (o desactivar el access log de Caddy en el lab).

### Usuarios inactivos y sesiones activas
21. Inactivo: rechazado en login (rama genérica). Middleware `EnsureUserIsActive` en todo el grupo autenticado → 401 y borra la sesión. Desactivar borra sus sesiones, incrementa `auth_version` y registra `user_deactivated`.
22. `GET /api/me/sessions` (id público = HMAC del id de sesión, IP, navegador/OS legible, última actividad, `is_current`), `DELETE /api/me/sessions/{publicId}`, `DELETE /api/me/sessions` (todas menos la actual; requiere contraseña). `PUT /api/me/password` (current_password, password, password_confirmation): cambia, incrementa `auth_version`, borra las demás sesiones y re-sella la actual.

### Acceso
23. Un solo middleware `menu.access:<menu_key>[,<min_level>]` → `AccessService::can()`: **primero** el menú debe existir y estar activo (si no, 403 incluso para super_admin); luego super_admin pasa; los demás requieren fila en `menu_user_access` con nivel ≥ mínimo. Cualquier excepción → 403.
24. `AccessService::campusScope(user)` y `AccessService::assertCampus(user, campusId)` para objetos por ID (super_admin: todos o el seleccionado; demás: solo su `campus_id`). Prueba con un recurso de ejemplo.
25. **Cobertura de rutas** (`RouteAccessCoverageTest`): recorre `Route::getRoutes()` (método + URI) bajo `api/*` y `sanctum/*`. Cada ruta debe estar en una de tres listas explícitas de la prueba: públicas (health, auth/config, auth/login, auth/two-factor-challenge, auth/forgot-password, auth/reset-password, csrf-cookie), "self" (`api/me/*`, `api/auth/logout`, `api/auth/verify`: `auth:sanctum` + EnsureUserIsActive + EnsureSessionIsCurrent) o protegidas (todo lo anterior + `menu.access:*`). Una ruta nueva sin clasificar hace fallar la prueba.

### Auditoría
26. Listener propio para cada evento; `meta` con **lista blanca por evento** (p. ej. `lockout`: scope y duración). Nunca contraseñas, tokens, secretos, códigos TOTP ni de respaldo, ni cuerpos de petición. Prueba que serializa todos los eventos y busca que no aparezcan los valores de prueba sensibles.

## Contrato HTTP (fijo por endpoint)
| Método y ruta | Éxito | Error |
|---|---|---|
| GET `/sanctum/csrf-cookie` | 204 | — |
| GET `/api/auth/config` | 200 `{ captcha: { driver, site_key }, password_min: 12, branding: { institution_name, logo_url } }` (marca de la institución definida en `BRANDING_INSTITUTION_SLUG`; null si no hay → el front usa el logo de Open SICAAD) | — |
| GET `/api/branding/logo` | 200 imagen con cache (pública; solo el logo de la institución de branding, nunca rutas arbitrarias) | 404 |
| POST `/api/auth/login` `{ email, password, captcha_token? }` | 200 `{ two_factor_required: false, user }` o `{ two_factor_required: true }` | 422 genérico, 429 IP, 422 `{ captcha_required: true }` cuando aplique |
| POST `/api/auth/two-factor-challenge` `{ code? , recovery_code? }` | 200 `{ user }` | 422 `Código inválido`, 410 `{ code: "challenge_expired" }` |
| POST `/api/auth/logout` | 204 | — |
| POST `/api/auth/forgot-password` `{ email, captcha_token? }` | 200 `{ message }` (idéntico siempre) | 429 |
| POST `/api/auth/reset-password` `{ token, email, password, password_confirmation }` | 200 `{ message }` | 422 genérico |
| GET `/api/auth/verify` | 204 | 401 / 403 |
| GET `/api/me` | 200 `{ user, access_level, institution, campus, two_factor: { enabled, required, satisfied } }` | 401 |
| GET `/api/me/menus` | 200 árbol `[ { key, label, icon, route, level, children } ]` | 401/403 |
| PUT `/api/me/password` | 204 | 422 |
| POST `/api/me/confirm-password` `{ password }` | 204 (marca `password_confirmed_at` en sesión) | 422 |
| POST `/api/me/two-factor/enable` | 200 `{ qr_svg, secret }` | 423 `{ code: "password_confirmation_required" }` |
| POST `/api/me/two-factor/confirm` `{ code }` | 200 `{ recovery_codes: [...] }` | 422 |
| POST `/api/me/two-factor/recovery-codes` `{ password, code }` | 200 `{ recovery_codes }` | 422 |
| DELETE `/api/me/two-factor` `{ password, code }` | 204 | 422 |
| GET `/api/me/sessions` · DELETE `/api/me/sessions/{id}` · DELETE `/api/me/sessions` `{ password }` | 200 / 204 / 204 | 404 / 422 |

`user` = `{ id, name, email }`. Sin envoltura `{ success, data }` en auth: el contrato es exactamente el de la tabla.

## Datos iniciales
- Seeder de `access_levels` y menús base: `dashboard`, `settings`, `settings.security`.
- Comando `open-sicaad:create-admin {--email=} {--name=}`: crea institución/plantel demo si no hay, crea super_admin con contraseña generada (mostrada una vez). Idempotente por email.
- `DatabaseSeeder` local: "Institución Demo", 2 planteles, un `administrator` y un `reader` con correos `@example.org`. Nunca datos reales.

## Pruebas (Feature, BD `*_test`)
Cubrir cada regla numerada: login ok/fallido/inactivo/inexistente con mismo cuerpo y `Hash::check` en todas las ramas; frenado por IP, por cuenta+IP (otra IP sí entra), por cuenta (no bloquea, pide captcha); regeneración e invalidación de sesión; reset (correo encolado, respuesta idéntica, token de un solo uso, dos resets concurrentes → solo uno gana, sesiones y desafío borrados); 2FA (enable → confirm → códigos una vez; no hay endpoint de lectura; login exige desafío; código repetido rechazado por anti-replay; recovery de un solo uso; desafío vencido 410; desafío invalidado tras reset; 5 intentos por usuario); super_admin sin 2FA o sin 2FA en la sesión → 403 y `verify` 403; `auth_version` invalida otras sesiones al cambiar contraseña; `menu.access` (menú inactivo niega a super_admin, sin fila niega, nivel bajo niega); `assertCampus`; atributos de cookie en modo producción; `RouteAccessCoverageTest`; auditoría sin secretos.

## Entrega
`## Resultado` en este archivo: archivos, migraciones, comandos → resultado (número de pruebas), desviaciones, riesgos, lo no verificado, y un `curl` de punta a punta vía Caddy (`localhost:8100`) con cookie jar: csrf → login → me → logout.
