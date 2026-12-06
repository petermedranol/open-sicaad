# Receta: pantalla nueva

Ejemplo completo: `features/settings/security/security.page.ts`.

1. **Backend primero**: la fila de `menus` (key, label, `icon`, route) y el acceso por usuario/nivel; confirmar el contrato HTTP y tiparlo en `core/models/api.ts`. Sin menú no hay acceso, ni siquiera para super_admin.
2. **Servicio** en `core/services/<modulo>.service.ts` (o `features/<modulo>/<modulo>.service.ts` si es solo del módulo): `HttpClient` + `firstValueFrom`, rutas con `ApiConfigService.url()`. Tras mutaciones que cambien el estado de otro usuario/pestaña: `AuthService.emitChange('user_changed')`.
3. **Ruta** en `app.routes.ts`, dentro del grupo con sesión (`app-layout`, que ya trae `authGuard` y `twoFactorEnrollmentGuard`): `{ path: 'modulo', title: 'Módulo · Open SICAAD', loadComponent: () => import('./features/modulo/modulo.page').then(m => m.ModuloPage) }`. Rutas públicas van bajo `auth-layout` con `guestGuard` (excepto `/reset-password`, que no lo usa a propósito).
4. **Ícono**: agregar el `lucide*` que falte a `shared/ui/icons.ts` (import y `APP_ICONS`) y, si el backend usa otro nombre, un alias en `ALIASES`. Probar con `lucideName('nombre')`.
5. **Página** `*.page.ts` standalone, `OnPush`, plantilla inline: `<h1 class="text-2xl font-semibold mb-4">` + cards `.surface-card`. Selector `app-<nombre>-page`.
6. **Estados obligatorios**:
   - Carga: `<app-loading />` (o `loading loading-spinner` en botones con `[disabled]="busy()"`).
   - Vacío: texto corto y, si aplica, la acción que lo resuelve ("Aún no hay …. Crea el primero.").
   - Error: `alert-soft alert-error` con ícono y mensaje del backend, o toast; con reintento si es de carga.
   - Éxito de mutación: toast. Confirmación destructiva: `app-confirm-dialog`.
7. **Estado de UI persistido** con `PreferencesService` (OBLIGATORIO; ver `preferences.md`).
8. **Sincronización entre pestañas**: preferencias ya se sincronizan solas (evento `storage`). Si la pantalla cambia sesión/seguridad/plantel, emitir `user_changed` por `AuthService` (canal `open-sicaad-auth`; payload solo `{type,userId?,at}`, jamás datos). No abrir otros canales.
9. **Pruebas**: unitarias de servicio/guard/componente con lógica (Vitest, `HttpTestingController`, `provideRouter([])`); si hay tabla/árbol, prueba de render; Playwright para el flujo principal y la persistencia. Añadir mock en `src/environments/mock-api.ts` solo para endpoints nuevos (el build por defecto no lo incluye).
10. **Documentar**: si cambias convenciones, actualizar `docs/frontend/ui-design-rules.md`.

## Convenciones de formulario
Labels con `for`/`id`, ícono lucide de 16 px en el label si ayuda, `input input-bordered w-full`, `autocomplete` correcto, error bajo el campo con `role="alert"`, botón principal `w-full` en auth o `self-start` en cards, deshabilitar mientras `busy()`. Contraseñas: `app-password-input` (mostrar/ocultar, medidor con `[meter]`). Códigos: `app-otp-input`.

## Qué NO hacer
Hex sueltos; `bg-base-100` sin borde (usar `.surface-card`); `max-w` que estreche la página; pestañas nuevas; `alert/confirm/prompt`; `localStorage` directo; guardar tokens; `innerHTML` con datos del servidor (SVG del QR va como `<img data-uri>`); estilos de v5 (naranja/ámbar/esmeralda).
