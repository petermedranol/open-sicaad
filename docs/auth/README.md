# Autenticación y acceso — análisis y decisiones

Módulo base de Open SICAAD. Se reconstruye desde cero tomando el **diseño** de `sicaad_actualizacion` (Sanctum por cookie, niveles de acceso, accesos por menú, alcance por plantel, shell Angular), no su código. Sin datos ni contraseñas legacy.

## Lo que se corrige respecto a sicaad_actualizacion

| Hallazgo en v5 | En Open SICAAD |
|---|---|
| `users.is_active` no se valida: un usuario desactivado sigue entrando | Se valida en el login **y en cada petición**; desactivar cierra sus sesiones |
| Bloqueo solo por IP; captcha/validación no cuentan | Bloqueo escalonado **por IP y por cuenta** |
| `CheckModuleAccess` con válvula `enforce=false` y menús `is_free` abiertos | Un solo middleware `menu.access:<key>`, **rechaza por defecto**, sin válvula |
| Rutas solo con `auth:sanctum` sin control de módulo | Prueba automática que falla si una ruta de la API no declara su acceso |
| Login exitoso solo en `Log::info`; auditoría no registra auth | Tabla `auth_events` con todos los eventos de autenticación |
| Sin recuperación de contraseña ni 2FA | Recuperación por correo, 2FA TOTP con códigos de respaldo, sesiones activas |
| Captcha Turnstile obligatorio | Captcha por driver (`none` / `turnstile` / `hcaptcha`), `none` por default |
| Dos `AccessController` solapados; plantel en dos lugares (`users.campus` e `id_plantele`) | Un servicio de acceso; `users.campus_id` como única fuente |
| Front navega a `/auth/login` inexistente; guard de permisos solo cosmético | Rutas reales; el front solo oculta, el backend decide |

## Decisiones

| # | Decisión | Estado |
|---|---|---|
| D1 | Credencial: **email** (normalizado a minúsculas) | Confirmada por el usuario |
| D2 | Fase 1 incluye: entrar/salir, bloqueo, **recuperar contraseña, 2FA TOTP, captcha configurable, sesiones activas** | Confirmada |
| D3 | Sesión **Sanctum SPA por cookie** (mismo origen vía Caddy), no tokens. Tokens solo para integraciones futuras | Propuesta (mismo esquema que v5) |
| D4 | ~~Laravel Fortify~~ → **endpoints propios** sobre primitivas de Laravel (guard, password broker, RateLimiter) + `pragmarx/google2fa`. Fortify reexpone semilla y códigos de respaldo por GET, no tiene anti-replay atómico ni revoca sesiones al restablecer, y registra rutas fuera de nuestro control de acceso | Cambiada en rev. 2 (revisión de Codex) |
| D5 | Sesiones en **Postgres** (`SESSION_DRIVER=database`): la tabla `sessions` trae `user_id`, IP y user agent, que es lo que necesita "sesiones activas". Valkey sigue para cache y colas | Propuesta |
| D15 | **Sin "Recordarme"** en fase 1 (una cookie persistente no se puede revocar por dispositivo sin tabla de dispositivos) | Nueva en rev. 2 |
| D16 | Frenado de login: bloqueo duro por IP y por cuenta+IP; por cuenta global **nunca bloquea** (captcha + demora), para que nadie pueda dejar fuera a otro usuario a propósito | Nueva en rev. 2 |
| D17 | `users.auth_version`: cambiar contraseña, 2FA o desactivar invalida al instante todas las demás sesiones | Nueva en rev. 2 |
| D6 | Hash **Argon2id** | Propuesta |
| D7 | 2FA **obligatorio para super_admin** (sin 2FA solo puede entrar a configurarlo); opcional para los demás | Propuesta |
| D8 | Niveles de acceso: `reader`, `operator`, `administrator`, `super_admin` (labels: Lectura, Capturista, Administrador, Super administrador) | Propuesta |
| D9 | Multi-institución desde el inicio: `institutions` → `campuses`; `users.institution_id`, `users.campus_id` (null solo para super_admin). Alcance: super_admin todo con selector; los demás solo su plantel | Propuesta (regla de v5) |
| D10 | RLS de Postgres como segunda barrera: **fase 2**, cuando existan tablas de dominio. En fase 1 el alcance es en la app y el esquema queda listo (`campus_id`) | Propuesta |
| D11 | Rust no autentica en fase 1. Cuando `core` tenga endpoints protegidos: Caddy `forward_auth` contra `GET /api/auth/verify` de Laravel (una sola fuente de verdad de la sesión) | Propuesta, se decide en el primer endpoint protegido de core |
| D12 | Frontend: Angular última estable + **Tailwind 4 + daisyUI 5 + Angular CDK**, íconos lucide (`@ng-icons/lucide`, una sola librería). Mismo esquema de carpetas y componentes que v5 | Recomendación aceptada |
| D13 | Tema **monocromático azul** estilo Chromium: azul `#1A73E8` + grises neutros; colores de estado solo con ícono o texto. Regla 70/20/10 de v5 adaptada: 70% neutros, 20% tintes azules, 10% azul saturado | Confirmada por el usuario |
| D14 | Angular servido por Caddy como estático en `/` (rutas por path, sin `#`, con fallback a `index.html`); `/api` a Laravel. Mismo origen, así que las cookies funcionan sin CORS | Propuesta |

## Fases

1. **Backend auth** → `01-spec-backend-auth.md`
2. **Frontend: shell + pantallas de auth** → `02-spec-frontend-shell.md`
3. Administración de usuarios, menús y accesos (siguiente módulo; fuera de esta fase).

## Revisión de la spec (Codex, 2026-12-05)

16 hallazgos; **16 aceptados** (ninguno descartado). Los 7 ligados a Fortify se resolvieron con D4; el resto quedó como reglas numeradas en la spec 01 rev. 2: bloqueo de cuentas ajenas (D16), enumeración por tiempo (hash señuelo) y en recuperación (correo encolado), desafío 2FA con caducidad y versión de credenciales, anti-replay TOTP atómico, códigos de respaldo hasheados y de un solo uso, 2FA de super_admin exigido en la sesión actual, reset atómico que revoca sesiones, driver de sesión contradictorio en el compose, menú inexistente autorizado a super_admin, CSRF en entradas directas, atributos `__Host-`/`Secure`, secretos en auditoría y token en `Referer`, y contrato HTTP fijo por endpoint.

Flujo: Codex revisa estas specs antes de implementar (es autenticación); implementer construye la fase 1, Codex revisa el resultado, Opus clasifica los hallazgos, el usuario prueba.
