# Tema, densidad y componentes

Fuente: `apps/web/src/styles.css` y `docs/frontend/ui-design-rules.md`. Inspiración (adaptada de naranja/ámbar/esmeralda a azul): skill v5 `module-ui-design`.

## Tokens
| Uso | Claro | Oscuro |
|---|---|---|
| primary (acción, enlace, foco, activo) | `#1A73E8` | `#8AB4F8` |
| secondary | `#174EA6` | `#AECBFA` |
| accent (tintes) | `#8AB4F8` | `#8AB4F8` |
| base-100 cards/topbar/sidebar · base-200 fondo · base-300 relleno/hover | `#FFF` · `#F8F9FA` · `#F1F3F4` | `#202124` · `#292A2D` · `#35363A` |
| texto base-content | `#202124` | `#E8EAED` |
| borde `border-line` / `--line` | `#DADCE0` | `#46484D` |
| success / warning / error | `#1E8E3E` / `#F9AB00` / `#D93025` | `#81C995` / `#FDD663` / `#F28B82` |
Tailwind: `bg-primary/10` o `color-mix(in oklab, var(--color-primary) 14%, transparent)` para tintes (estado activo, loseta, badge `soft`).

## Cuándo cada color
- Neutros (70 %): fondos, texto (`opacity-70` para secundario), bordes, cabeceras de tabla.
- Tintes azules (20 %): ítem de menú activo, losetas de ícono, `badge-soft`, `alert-soft`, hover.
- Azul saturado (10 %): un `btn-primary` por vista, enlaces, foco, barra de progreso.
- Estados: `alert-soft alert-success|warning|error|info` con ícono; error de campo en `text-error text-sm` + `role="alert"`.

## Densidad (uso diario)
`text-sm` por defecto, máximo `font-semibold`; títulos de página `text-2xl font-semibold`, de card `font-medium`. Renglones de 40–44 px, rellenos 12–20 px (`p-5` en cards), `tabular-nums` en cifras, transiciones de 150 ms, sin sombras fuertes. Una sola acción principal por vista; secundarias `btn`/`btn-outline`, terciarias `btn-ghost`, destructivas `btn-error` solo dentro de un modal de confirmación.

## Cards y losetas
- Card: `<section class="surface-card p-5" aria-labelledby="...">` con `<h2 id=...>`.
- Loseta de ícono de 32 px: contenedor `size-8 rounded-lg bg-primary/10 text-primary grid place-items-center` con `ng-icon size="18"`; una por tarjeta/KPI, nunca de color de estado salvo que signifique estado.
- Rejilla de cards: `grid gap-4 xl:grid-cols-2` (ver Seguridad). Contenido a todo el ancho de `main`.

## Tablas (DataTable)
Convención heredada de v5: **5 filas por página** por defecto (paginación), búsqueda con **resaltado** del término (`<mark>` con tinte azul, escapando HTML), orden por columna, estado vacío y de carga. Hasta que exista un `DataTable` compartido en `shared/ui/`, usar `table table-sm` dentro de `overflow-x-auto` (ver sesiones en `security.page.ts`), acciones por fila como `btn btn-xs btn-ghost`, cabecera de acciones `sr-only`. Si creas el `DataTable`, ponlo en `shared/ui/data-table/`, con claves de preferencias (`<modulo>.<tabla>.pageSize|sort|columns`).

## Selects
`select select-bordered` nativo hasta 5 opciones; con **más de 5 opciones, select con búsqueda** (combobox accesible con CDK Overlay: `role=combobox/listbox`, flechas, Enter, Escape). Recordar la última selección en preferencias cuando sea un filtro.

## Modales y visor
`<app-confirm-dialog title message confirmLabel [danger] [busy] [confirmDisabled] (confirmed) (closed)>` con contenido proyectado (ver los cuatro modales de `security.page.ts`). Visor de documentos/imágenes: modal daisyUI (`modal-box` ancho) con `<img>`/`<iframe sandbox>`, nunca `window.open` ni `target="_blank"` para archivos propios. Nada de `alert/confirm/prompt`.

## Toasts
`ToastService.success|error|info(texto)`; errores de red con mensaje del backend o fallback en español. Duración 5–7 s, cerrables.

## Menú lateral
Árbol de `GET /api/me/menus` → `app-sidebar-menu`. Colapsado = flyout CDK (hover con retardo 120 ms, cierre con tolerancia 280 ms, clic/Enter/Espacio/→, Escape devuelve el foco, cascada, tooltip). Estado en preferencias (`sidebar.collapsed`, `sidebar.expandedGroups`). Un módulo nuevo solo agrega su fila de menú en el backend y el `icon` en `shared/ui/icons.ts`.

## Alcance
`super_admin`: todo, con selector de plantel; los demás solo su plantel, sin selector (el backend valida). El front lee `campus` de `/api/me`.
