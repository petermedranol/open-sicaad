# 02 — Spec: frontend Angular (shell + pantallas de autenticación)

Contexto: `README.md` (D12–D14). Depende del backend de `01-spec-backend-auth.md`. Proyecto nuevo en `apps/web`.

## Stack y scaffolding
- Angular última estable vía Angular CLI dentro de Docker (imagen `node` LTS con versión fija), standalone, signals, la configuración por defecto del CLI (zoneless si es el default). Estricto en TypeScript.
- Tailwind CSS 4 (`@tailwindcss/postcss`) + daisyUI 5 (plugin en CSS: `@plugin "daisyui"`), Angular CDK, `@ng-icons/core` + `@ng-icons/lucide` (una sola librería de íconos).
- Contenedor `web` en el compose: `ng build --watch --configuration development` a un volumen que Caddy sirve en `/` con `try_files {path} /index.html`. `/api/*` y `/sanctum/*` siguen a Laravel, `/core/*` a Rust. Target `prod` del Dockerfile: build de producción copiado a la imagen de Caddy.
- Make: `web-build`, `web-test`, `web-lint`, `web-shell`.

## Tema (D13)
Temas daisyUI `open-sicaad` (claro, default) y `open-sicaad-dark`, definidos en CSS con `@plugin "daisyui/theme"`:
- primary `#1A73E8`, primary-content `#FFFFFF`; secondary `#174EA6`; accent `#8AB4F8`; neutral `#3C4043`; base-100 `#FFFFFF`, base-200 `#F8F9FA`, base-300 `#F1F3F4`, base-content `#202124`; bordes `#DADCE0`; info = primary; success `#1E8E3E`, warning `#F9AB00`, error `#D93025` (solo estados, siempre con ícono o texto).
- Oscuro: base-100 `#202124`, base-200 `#292A2D`, base-300 `#35363A`, base-content `#E8EAED`, primary `#8AB4F8`, primary-content `#202124`.
- Regla 70/20/10 (neutros / tintes azules / azul saturado). Sin degradados en superficies.
- Documentar en `docs/frontend/ui-design-rules.md` (corto: paleta, cuándo usar cada color, cards, botones, tablas).

## Estructura (mismo esquema que v5)
```
src/app/
├── app.config.ts, app.routes.ts
├── core/services/        api-config, auth.service, toast.service, theme.service
├── core/interceptors/    credentials (withCredentials + X-Requested-With), session-expired (401/419 → /login con returnUrl)
├── core/guards/          auth.guard, guest.guard, two-factor-enrollment.guard
├── shared/layouts/       auth-layout (login y afines), app-layout (sidebar + topbar + contenido full width)
├── shared/ui/            sidebar-menu, topbar, user-menu, logo, toast-container, confirm-dialog (modal daisyUI), loading, password-input (mostrar/ocultar + medidor), otp-input
└── features/
    ├── auth/pages/       login, forgot-password, reset-password, two-factor-challenge
    ├── dashboard/        página de inicio vacía con bienvenida
    └── settings/security/ cambiar contraseña, 2FA (QR + confirmar + códigos de respaldo + deshabilitar), sesiones activas
```
- XSRF con el soporte nativo de Angular (`withXsrfConfiguration({ cookieName: 'XSRF-TOKEN', headerName: 'X-XSRF-TOKEN' })`); antes del login, `GET /sanctum/csrf-cookie`.
- Rutas por path (sin hash). `**` → página 404 real, no redirect silencioso.

## Comportamiento
- **Contrato**: exactamente la tabla "Contrato HTTP" de la spec 01 rev. 2 (sin envoltura `{ success, data }` en auth). Tipar cada respuesta.
- **Login**: email + contraseña (sin "Recordarme", D15); captcha si `GET /api/auth/config` dice driver ≠ `none` o si el login responde `captcha_required: true` (cargar el script del proveedor bajo demanda). Error genérico del backend tal cual. Si responde `two_factor_required: true` → pantalla de código (6 dígitos, opción "usar código de respaldo"); en 410 `challenge_expired` volver al login con aviso.
- **CSRF**: `GET /sanctum/csrf-cookie` antes de la primera mutación de cualquier pantalla pública (login, forgot, reset), no solo en login.
- **Reset**: al cargar `/reset-password`, leer `token` y `email` de la URL, guardarlos en memoria y quitarlos de la barra con `history.replaceState` antes de cualquier petición o recurso externo.
- **Shell**: sidebar desde `GET /api/me/menus` (árbol, ícono lucide por `icon`, colapsable), topbar con logo, nombre, plantel y menú de usuario (Seguridad, Tema claro/oscuro, Cerrar sesión). Si `/api/me` indica 2FA requerido sin enrolar → redirigir a Seguridad con aviso fijo.
- **Seguridad**: cambiar contraseña; 2FA con confirmación de contraseña previa (modal; ante 423 `password_confirmation_required` abrir el modal y reintentar), QR SVG y clave para copiar (solo durante el enrolamiento; no hay forma de volver a verlos), campo de confirmación, códigos de respaldo mostrados **una sola vez** con aviso, botón copiar y descargar `.txt`; regenerar códigos o deshabilitar 2FA piden contraseña + código; sesiones activas en tabla con "Cerrar" por fila y "Cerrar todas las demás" (pide contraseña en modal).
- **Sincronización entre pestañas** (`core/services/auth-sync.service.ts`, `BroadcastChannel('open-sicaad-auth')`):
  - Eventos: `logged_in`, `logged_out`, `session_expired`, `user_changed` (2FA enrolado, contraseña cambiada, cambio de plantel/selector). Payload solo `{ type, userId?, at }`: **nunca** tokens, datos personales ni respuestas de la API.
  - El mensaje es solo un aviso: la pestaña receptora **re-verifica con `GET /api/me`** y actúa según el servidor (la cookie de sesión ya es compartida; el canal solo hace que la UI reaccione al instante).
  - `logged_out` / `session_expired`: limpiar estado en memoria (signals, caches de servicios, menús) y navegar a `/login` con toast "Tu sesión se cerró en otra pestaña".
  - `logged_in` en una pestaña que está en `/login`: ir a `returnUrl` o dashboard. Si llega con un `userId` distinto al usuario cargado: recargar la app completa (`location.reload()` tras limpiar estado) para no mezclar datos de dos usuarios.
  - Emitir desde un solo lugar (auth.service y el interceptor de sesión expirada); ignorar los mensajes propios; cerrar el canal en `DestroyRef`.
  - Respaldo con el evento `storage` (clave `open-sicaad-auth-event`, se escribe y se borra) solo si `BroadcastChannel` no existe.
  - Pruebas unitarias: logout en pestaña A dispara limpieza y navegación en B (simular con dos instancias del servicio); mensaje con otro `userId` provoca recarga; payload sin campos extra. Playwright: dos páginas del mismo contexto, logout en una → la otra termina en `/login` en ≤ 2 s.
- Convenciones de v5: nunca `alert/confirm/prompt` nativos (modal daisyUI + toast); páginas a todo el ancho; cards `bg-base-100 shadow border-base-300`; labels en español, código en inglés; accesible (labels asociados, foco visible, navegable con teclado).
- Logo: componente único `shared/ui/logo` con el logo de Open SICAAD (placeholder SVG con el texto hasta que se elija el definitivo). **Marca institucional**: si `GET /api/auth/config` trae `branding.logo_url`, el login y el topbar muestran el logo de la institución (en su color original, es contenido del cliente) y debajo del formulario un "con tecnología de Open SICAAD" discreto con el isotipo pequeño.
- Layout del login (referencia: v5): card centrada sobre fondo base-200, logo arriba, campos con ícono lucide en el label, botón mostrar/ocultar contraseña, botón principal a todo el ancho; en el tema azul monocromático.

## Pruebas
- Unitarias (runner por defecto del CLI): auth.service (login con/ sin 2FA, logout), guards, interceptor de sesión expirada, sidebar renderiza árbol.
- Smoke E2E por curl no aplica; en su lugar Playwright (contenedor `mcr.microsoft.com/playwright` con versión fija) con 3 escenarios: login correcto llega al dashboard; credenciales malas muestran error; logout regresa a login. Target `make e2e`.
- `ng lint` (angular-eslint) limpio.

## Entrega
`## Resultado` en este archivo con archivos, versiones reales, comandos → resultado, capturas de Playwright (rutas) de login y dashboard en claro y oscuro, desviaciones y lo no verificado.

## Resultado

**Fecha:** 2026-12-05. Código en `apps/web`; sin commit.

### Archivos
- `apps/web/`: proyecto Angular (standalone, signals, zoneless por defecto del CLI, `strict: true`). Estructura según la spec: `core/{services,interceptors,guards,models}`, `shared/{layouts,ui}`, `features/{auth/pages,dashboard,settings/security,not-found}`; además `core/services/reset-params.service.ts` (token/email fuera de la URL), `core/guards/challenge.guard.ts` (la pantalla del código 2FA solo existe tras un login con `two_factor_required`) y `security.service.ts`.
- Mock del contrato: `apps/web/src/environments/mock-api.ts`, solo importado por `environment.mock.ts` (`ng build --configuration mock`). El build por defecto (`environment.ts`, `extraInterceptors: []`) no lo incluye (verificado: sin rastro en `dist/web`) y le pega a la API real.
- Marca: `public/brand/open-sicaad-mark.png` (recorte del isotipo), `public/brand/open-sicaad-logo.svg` (logotipo con texto), favicons (`favicon.ico`, 32/192/512 px, `apple-touch-icon.png`) generados desde `docs/brand/open-sicaad-mark.png`.
- Infra: `infra/web/{Dockerfile,Caddyfile.prod,Dockerfile.dockerignore}` (targets `dev`, `build`, `prod`); servicio `web` y montaje `./apps/web/dist:/srv/web:ro` en `docker-compose.yml`; ruta `/` (estático con `try_files {path} /index.html`) en `infra/caddy/Caddyfile`, sustituyendo el placeholder 404; targets `web-install`, `web-build`, `web-test`, `web-lint`, `web-shell`, `web-build-prod`, `e2e` en el `Makefile`.
- Docs: `docs/frontend/ui-design-rules.md`.

### Versiones reales
Node 24.23.0 (imagen `node:24.23.0-bookworm-slim`), npm 11.21.3, Angular 22.3.2, Angular CDK 22.3.2, TypeScript 6.0.3, Tailwind 4.3.5, daisyUI 5.8.3, `@ng-icons/core` y `@ng-icons/lucide` 36.2.0, angular-eslint 22.8.0, Vitest 5.1.2 (runner por defecto del CLI), `@playwright/test` 1.65.2 con `mcr.microsoft.com/playwright:v1.65.2-noble`.

### Comandos → resultado
- `make web-lint` → limpio (0 errores).
- `make web-test` → 26 pruebas unitarias en 6 archivos, todas pasan (auth.service con/sin 2FA y logout, guards, interceptor de sesión expirada, sidebar con árbol, `auth-sync` y `reset-params`).
- `make web-build` (producción, API real) → OK; inicial 369 kB raw (91 kB transferidos).
- `make e2e` (mock) → 14 pruebas Playwright, todas pasan: login correcto, credenciales malas, logout, returnUrl, login con 2FA (código y respaldo), reset sin token en la URL, 404 real, super_admin sin 2FA llevado a Seguridad, enrolamiento 2FA con modal de contraseña (423) y códigos una sola vez, BroadcastChannel (logout en A lleva a B a `/login` en ≤ 2 s; login en A mueve a B; payload sin datos personales) y las 4 capturas.
- `docker build --target prod` (`make web-build-prod`) → OK. `docker compose config -q` y `caddy validate` → válidos. El servicio `web` (`ng build --watch`) arranca y escribe en `apps/web/dist/web/browser`.
- Unitarias de BroadcastChannel (dos instancias del servicio): logout en A limpia y navega en B; otro `userId` provoca recarga (`RELOAD_APP` inyectable); payload sin campos extra.

### Capturas (Playwright, contra el MOCK del contrato)
`apps/web/e2e/screenshots/login-claro.png`, `login-oscuro.png`, `dashboard-claro.png`, `dashboard-oscuro.png`.

### Mock
`ng build --configuration mock` simula el contrato completo (CSRF exigido con `X-XSRF-TOKEN`, sesión en cookie compartida entre pestañas, 2FA, sesiones). Usuarios, contraseña `Password12345`: `ana@example.org` (administrador), `twofa@example.org` (código `123456`, respaldo `AAAA-BBBB-CCCC`), `super@example.org` (2FA obligatorio sin enrolar). Token de reset válido en el mock: `valid-token`.

### Desviaciones
- `dist` va a un bind mount (`apps/web/dist`) en vez de un volumen con nombre (evita problemas de permisos con el usuario del host); Caddy sirve `/srv/web/web/browser`.
- `/api/me` y `/api/me/menus`: el contrato no fija la forma de `access_level`, `institution` ni `campus`; el front acepta `{key,name}` o string y `{id,name}`. `ActiveSession` (`id, ip, browser, last_activity, is_current`) también es una suposición sobre la spec 01 §22 (que no lista nombres de campo).
- El orden de rutas pone primero el grupo con sesión (un padre `''` sin hijo `''` casaría con `/` en Angular).
- `make e2e` usa por defecto el build mock; con `E2E_MODE=real E2E_BASE_URL=...` apunta al stack real.
- `ng lint` solo cubre `src/`; `e2e/` y `playwright.config.ts` quedan fuera.

### No verificado
- Contra la API real: nada (la API Laravel Rust no estaba lista). Caddy sirviendo `/` con el stack completo tampoco (solo se validó la sintaxis y el servicio `web` por separado).
- Captcha (Turnstile/hCaptcha): componente con carga bajo demanda del script, sin prueba (el mock usa `driver: none`).
- Logo institucional (`branding.logo_url`) sin prueba visual.
- Accesibilidad solo revisada con las reglas de `templateAccessibility` de angular-eslint, no con una herramienta de auditoría.

### Ajustes posteriores (feedback del usuario y revisión de Codex)
- **Sidebar colapsado**: flyout con CDK Overlay (hover con retardo de 120 ms y tolerancia de cierre de 280 ms, clic, Enter/Espacio/flecha derecha, Escape devuelve el foco al ícono, cascada, tooltip en ítems sin hijos, se cierra al navegar o expandir; `aria-expanded`, `role=menu/menuitem`). Pruebas unitarias del flyout (6).
- **Íconos**: alias y registro ampliado (`home` → `lucideHome`, etc.); el respaldo es `lucideCircle`. El menú real manda `/dashboard`: se añadió la ruta `dashboard`.
- **Sesiones activas**: "Última actividad" relativa en es-MX con fecha completa en tooltip.
- **Preferencias** (`preferences.service.ts`): ver `docs/frontend/ui-design-rules.md` § Estado de la interfaz. El backend aún no exponía `/api/me/preferences` (404): la capa servidor está implementada y probada en unitarias y con el mock, pero NO contra la API real.
- **Codex**: logout solo limpia/anuncia si el POST responde bien (si no, toast y la sesión sigue); epoch contra la carrera de `/api/me`; los códigos de respaldo se muestran antes de refrescar el estado; `/reset-password` sin `guestGuard`; token/email salen de la barra con un script inline en `index.html` y viajan en `window.__resetParams` (el componente lo toma y lo borra). Caddy no tiene CSP hoy, así que no hizo falta hash.
