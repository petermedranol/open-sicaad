---
name: open-sicaad-ui
description: Usar en cualquier pantalla o componente de apps/web (Open SICAAD, Angular + Tailwind 4 + daisyUI 5). Fija stack, estructura, tema azul monocromático, receta de pantalla nueva, persistencia obligatoria del estado de UI, textos en español y verificación.
---

# Open SICAAD: UI de apps/web

Lee esto antes de crear o tocar cualquier pantalla. Fuentes de verdad: `docs/frontend/ui-design-rules.md` (paleta y componentes) y `docs/auth/02-spec-frontend-shell.md` (spec y `## Resultado`). Detalle en `references/`:
`theme-and-components.md` (tema, densidad, cards, tablas, modales) · `screen-recipe.md` (receta paso a paso) · `preferences.md` (estado de UI) · `design-guidelines-overrides.md` (web-design-guidelines) · `verification.md`.

## Stack (versiones reales, 2026-12)
Angular 22.3 standalone, signals, zoneless (default del CLI), `strict: true` · Tailwind 4.3 (`@tailwindcss/postcss`) · daisyUI 5.8 (`@plugin` en CSS) · Angular CDK 22 (Overlay, A11y, Clipboard) · `@ng-icons/core` + `@ng-icons/lucide` 36 (única librería de íconos) · Vitest (runner por defecto) · Playwright 1.65 · Node 24.23 en Docker. Todo corre en Docker (`make web-*`, `make e2e`); no hay Node en el host.

## Estructura (`apps/web/src/app/`)
```
core/{services,interceptors,guards,models}   api-config, auth, auth-sync, preferences, theme, toast, security
shared/layouts/                              auth-layout (login y afines), app-layout (sidebar + topbar + contenido)
shared/ui/                                   logo, sidebar-menu, topbar, user-menu, toast-container, confirm-dialog,
                                             loading, password-input, otp-input, captcha, icons.ts, relative-time.ts
features/<modulo>/                           páginas `*.page.ts` (standalone, OnPush, plantilla inline)
```
Ejemplos canónicos: `features/settings/security/security.page.ts` (cards, modales, tabla, estados), `features/auth/pages/login.page.ts` (formulario), `shared/ui/sidebar-menu.ts` (CDK Overlay + preferencias), `shared/ui/confirm-dialog.ts` (modal), `core/services/preferences.service.ts`.

## Reglas que no se negocian
1. **Tema**: solo `open-sicaad` (claro, default) y `open-sicaad-dark`, definidos en `src/styles.css`. Usar tokens daisyUI (`bg-base-100`, `text-primary`, `border-line`); nunca hex sueltos. Regla 70/20/10: 70 % neutros, 20 % tintes azules, 10 % azul saturado (un solo `btn-primary` por vista). Sin degradados en superficies.
2. **Color = significado**: success/warning/error solo para estados y siempre con ícono o texto. Nada de naranja/ámbar/esmeralda (eso era v5).
3. **Cards**: clase `.surface-card` (base-100, borde `--line`, sombra mínima). Páginas a todo el ancho, sin `max-w` centrado.
4. **Modales y avisos**: `app-confirm-dialog` (daisyUI + CDK trap focus) y `ToastService`. Nunca `alert/confirm/prompt` nativos, nunca pestañas nuevas: documentos e imágenes se ven en un modal visor.
5. **Íconos**: lucide, registrados en `shared/ui/icons.ts` (`APP_ICONS`; `lucideName()` traduce el `icon` del backend; respaldo `lucideCircle`). `aria-hidden="true"` en íconos decorativos.
6. **Estado de UI persistido siempre** con `PreferencesService` (ver `references/preferences.md`). Obligatorio en todo módulo.
7. **Accesibilidad**: `label` asociado con `for`, foco visible, todo operable con teclado, `aria-*` correctos (`ng lint` aplica `templateAccessibility`).
8. **Código en inglés, textos de UI en español** (tú, mayúscula inicial; ver overrides).
9. **El front solo oculta; el backend decide** el acceso. Sin lógica de permisos "de verdad" en el cliente.
10. Contrato HTTP tipado en `core/models/api.ts`; sin envoltura `{ success, data }` en auth. Mutaciones públicas piden antes `GET /sanctum/csrf-cookie` (`ApiConfigService.ensureCsrf`).

## Patrones Angular del proyecto
- `ChangeDetectionStrategy.OnPush`, `inject()`, `signal/computed/effect`, `input()/output()/model()`; sin NgModules ni `@Input()` decoradores.
- Control de flujo `@if/@for/@switch` con `track`. Formularios con signals + `(input)`/`(submit)` (ver login) o `model()` en componentes de campo (`password-input`, `otp-input`).
- Rutas por path (sin hash), `loadComponent` perezoso, `title` en español, `**` → 404 real. Grupo con sesión primero en `app.routes.ts` (un padre `''` sin hijo `''` casaría con `/`).
- HTTP: interceptores `credentials` (cookies + `X-Requested-With`) y `session-expired` (401/419 con sesión → `/login?returnUrl=`). Nunca guardar tokens: la sesión es cookie Sanctum.
- Errores del backend: mostrar `error.message` tal cual (genéricos a propósito); 422/429/410/423 tienen manejo explícito en las páginas de auth.

## Delegar a subagentes
Los subagentes no ven esta skill: copia en su prompt `Reglas que no se negocian`, la receta de `references/screen-recipe.md` y la sección de preferencias. Exige: lint + test + build + e2e antes de reportar.

## Verificación mínima
`make web-lint && make web-test && make web-build`, `make e2e-real` (API real, 20/20) y revisión visual con agent-browser. Detalle y comandos en `references/verification.md`. No hacer commit sin autorización.
