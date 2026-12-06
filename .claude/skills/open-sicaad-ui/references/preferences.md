# Estado de UI: `PreferencesService` (obligatorio)

Convención del proyecto: **todo estado de UI se persiste siempre**. Archivo: `apps/web/src/app/core/services/preferences.service.ts`; doc: `docs/frontend/ui-design-rules.md` § Estado de la interfaz.

## API
```ts
private readonly prefs = inject(PreferencesService);
readonly collapsed = computed(() => this.prefs.get<boolean>('sidebar.collapsed', false)); // reactivo
toggle() { this.prefs.set('sidebar.collapsed', !this.collapsed()); }
```
`get<T>(key, default)` se puede leer en `computed`/plantilla; `set(key, value)` escribe al instante en `localStorage` y programa la subida al servidor (debounce 10 s). Valores JSON-serializables y pequeños (el objeto completo ≤ 16 KB).

## Capas
1. Local, inmediata: `open-sicaad:prefs:<userId>` (`guest` antes del login, solo tema). Si falla `localStorage` la app sigue.
2. Servidor: `GET/PUT /api/me/preferences` (`{ preferences, updated_at }`). Se hidrata tras `/api/me` y **antes de pintar el shell** (por eso el sidebar nace colapsado sin parpadeo); gana el más reciente por `updated_at`. En logout se hace PUT antes del POST (timeout ~2 s; si falla, se cierra igual).
3. Entre pestañas: evento `storage` de la clave actualiza los signals (independiente del canal de auth).

## Qué guardar (por módulo, clave `<modulo>.<elemento>.<propiedad>`)
Siempre: pestaña/tab activa, filtros y búsqueda de listados, orden, tamaño de página, columnas visibles/anchos, vista (tabla/tarjetas), secciones plegadas/expandidas, último elemento seleccionado en selectores de contexto, favoritos, modo compacto. Ejemplos: `alumnos.tabla.pageSize`, `alumnos.filtros`, `reportes.tab`, `sidebar.expandedGroups`, `theme`.
No guardar: datos de negocio, borradores con datos personales, tokens, valores de formularios sensibles, estado efímero (modal abierto, spinner).
Al restaurar, validar el valor (opción que ya no existe → usar el default).

## Prueba obligatoria: "cambiar → refresh → se conserva"
Playwright (ver `apps/web/e2e/prefs.spec.ts`), con usuario propio sembrado (aislamiento: `e2e/users.ts` y `scripts/seed-e2e-extra.sql`; añade un usuario nuevo ahí si tu prueba muta preferencias):
1. Login, cambiar el estado (colapsar sidebar, cambiar orden/filtro…).
2. `page.reload()` → sigue igual, sin parpadeo.
3. Logout → `localStorage.clear()` → login → sigue igual (viene del servidor).
Más una unitaria si hay lógica de restauración/validación. No se acepta un módulo con estado de UI sin esta prueba.
