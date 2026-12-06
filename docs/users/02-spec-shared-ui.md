# 02 — Spec: componentes compartidos para CRUD (frontend)

Contexto: `README.md` (D5, D7, D8, D20). Skill: `open-sicaad-ui`. Diseño de referencia (solo lectura): v5 `frontend/src/app/shared/business/data-table/` (builder `TableBuilder`, action-menu, mobile card) y `shared/ui/enhanced-select/`. Se construyen en `apps/web/src/app/shared/` y los usará primero Usuarios (spec 03).

## Componentes
| Componente | Ruta | Responsabilidad |
|---|---|---|
| `app-page-header` | `shared/ui/page-header` | título, descripción, acciones (botón primario "Nuevo …" + secundarios por proyección de contenido); full width |
| `app-data-table` | `shared/business/data-table` | tabla con datos del servidor según el contrato de listas (spec 01 §10) |
| `TableBuilder` | `shared/business/data-table/table-builder.ts` | API fluida para configurar la tabla (inspirada en v5) |
| `app-row-actions` | `shared/business/data-table/row-actions` | menú ⋮ por fila con CDK Overlay |
| `app-enhanced-select` | `shared/ui/enhanced-select` | select con búsqueda (obligatoria con > 5 opciones), simple/múltiple, opciones locales o asíncronas |
| `app-form-modal` | `shared/ui/form-modal` | modal de formulario: título, cuerpo proyectado, Guardar/Cancelar, estado ocupado, errores 422 por campo, foco al primer error, cerrar con Escape pidiendo confirmación si hay cambios sin guardar |
| `app-audit-drawer` | `shared/business/audit-drawer` | panel lateral "Historial" de un registro (`GET /api/audit/{type}/{id}`), con paginación "Cargar más" |
| `app-status-badge` | `shared/ui/status-badge` | estado con ícono + texto (activo/inactivo/pendiente) |
| `ListQuery`/`ListResponse<T>` | `core/models/list.ts` | tipos del contrato de listas + helper para construir `HttpParams` |

## DataTable (D7)
- Configuración con `TableBuilder`: `withLoader((params) => Observable<ListResponse<T>>)`, `addColumn({ key, label, sortable?, highlight?, template?, align?, width? })`, `addAction({ id, label, icon, danger?, visible?(row), handler(row) })`, `addFilter({ key, label, type: 'select'|'boolean', options|optionsLoader })`, `withSearch(placeholder)`, `withPagination({ itemsPerPage: 5, options: [5,10,25,50] })`, `withDefaultSort(key, dir)`, `withStateKey('users.list')`, `withMobileCard(template)`, `withBreakpoint('md')`, `withEmptyState({ title, description, action? })`.
- Paginación, búsqueda (debounce 300 ms), orden y filtros **en el servidor**. Cancela la petición anterior al cambiar parámetros (`switchMap`).
- **Estado persistido** con `PreferencesService` bajo `table.<stateKey>`: búsqueda, filtros, página, tamaño, orden. Al volver a la pantalla o refrescar, se restaura. Si la página guardada ya no existe (menos resultados), ir a la última válida.
- Resaltado de coincidencias en columnas con `highlight: true` (texto escapado antes de marcar; reutilizar el helper existente si hay, si no crearlo con prueba XSS).
- Estados: cargando (skeleton de filas, sin saltos de layout), vacío (con o sin búsqueda, mensajes distintos), error (mensaje + "Reintentar").
- Menú ⋮: botón con `aria-label="Acciones para <fila>"`, CDK Overlay, teclado (flechas, Enter, Escape), acciones peligrosas en rojo al final separadas.
- Móvil (< breakpoint): tarjetas con la plantilla dada y el mismo menú ⋮.
- `refresh()` público y `rowClick` opcional. Accesible: `<table>` semántica, `aria-sort`, `aria-live` para "N resultados".

## Reglas
1. Ningún componente hace peticiones por su cuenta salvo `audit-drawer` y los loaders que le pasen.
2. Textos en español con mayúscula inicial (overrides de `open-sicaad-ui`); tema azul con tokens.
3. Todo con `OnPush`, signals, standalone; sin dependencias nuevas salvo justificarlas.

## Página de muestra (solo configuración `mock`)
`/dev/components` con cada componente y un DataTable contra un loader mock de 57 filas (para probar paginación y búsqueda). No existe en el build por defecto.

## Pruebas
Unitarias: TableBuilder; DataTable (carga, cambio de página/tamaño/orden/búsqueda con debounce y cancelación, filtros, restauración de estado desde PreferencesService, página fuera de rango, estados vacío/error, resaltado escapado); row-actions (teclado, `visible`); enhanced-select (búsqueda, teclado, múltiple, async); form-modal (422 por campo, foco al primer error, confirmación al cerrar con cambios); audit-drawer (paginación). Playwright en modo mock sobre `/dev/components`: paginar, buscar, ordenar, refrescar y conservar estado; menú ⋮ con teclado; capturas claro/oscuro. Lint y build.

## Entrega
`## Resultado` aquí con archivos, API final de cada componente (firma real), pruebas con números, capturas y desviaciones.

## Resultado

**Fecha:** 2026-12-06. Código en `apps/web/src/app/`; sin commit; no se tocó `apps/api`, Docker ni Caddy, ni `/api/me`.

### Archivos
- `core/models/list.ts`: `ListQuery`, `ListMeta`, `ListResponse<T>`, `PER_PAGE_OPTIONS`, `toHttpParams(q)`.
- `shared/ui/`: `page-header.ts`, `status-badge.ts`, `enhanced-select.ts`, `form-modal.ts` (+ `app-field-error`, `fieldErrorsFrom`); íconos nuevos en `icons.ts`.
- `shared/business/data-table/`: `table-builder.ts`, `data-table.ts`, `row-actions.ts`, `highlight.ts`.
- `shared/business/audit-drawer/audit-drawer.ts`.
- Muestra (solo `--configuration mock`): `features/dev/components.page.ts`, ruta `/dev/components` vía `environment.extraRoutes` (vacío en el build por defecto: verificado, no aparece en `dist/web`). El mock (`environments/mock-api.ts`) ganó `GET /api/audit/…` (23 filas paginadas).
- Pruebas: `*.spec.ts` junto a cada componente; Playwright `e2e/components.spec.ts` (se salta en modo real).

### API final (firmas reales)
- **`TableBuilder<T>`** (fluida, `build(): TableConfig<T>`): `withLoader(q: ListQuery => Observable<ListResponse<T>>)`, `addColumn({ key, label, sortable?, highlight?, align?, width?, template?: TemplateRef<CellContext<T>> })`, `addAction({ id, label, icon, danger?, visible?(row), handler(row) })`, `addFilter({ key, label, type: 'select'|'boolean', options?, optionsLoader? })`, `withSearch(placeholder)`, `withPagination({ itemsPerPage?: 5, options?: [5,10,25,50] })`, `withDefaultSort(key, dir)`, `withStateKey(key)`, `withMobileCard(tpl)`, `withBreakpoint('sm'|'md'|'lg')`, `withEmptyState({ title, description?, action?: { label, handler } })`, y añadido `withRowLabel(row => string)` (nombre de la fila para el `aria-label`; por defecto el valor de la primera columna). `CellContext<T> = { $implicit, row, search }`.
- **`<app-data-table [config]="TableConfig<T>" [clickableRows]="false" (rowClick)="T">`**; público: `refresh()`, signals `state`, `rows`, `meta`, `loading`, `error`. Persistencia: `table.<stateKey>` = `{ search, filters, page, perPage, sort, dir }`, validada al restaurar (orden no ordenable, tamaño fuera de opciones, filtros desconocidos se descartan; página fuera de rango → última válida).
- **`<app-row-actions [actions] [row] [rowLabel]>`**: botón ⋮ (`aria-label="Acciones para <rowLabel>"`), CDK Overlay, ↓/↑/Home/End/Enter/Escape; peligrosas al final, en rojo y separadas; sin acciones visibles no se dibuja.
- **`<app-enhanced-select>`**: `inputId`, `options: SelectOption[]`, `optionsLoader: (search) => Observable<SelectOption[]>` (debounce 250 ms, cancela la previa), `multiple`, `placeholder`, `ariaLabel`, `clearable`, `disabled`, `[(value)]` (simple) / `[(values)]` (múltiple). Buscador visible con > 5 opciones o con loader (`SEARCH_THRESHOLD = 5`). `SelectOption = { value, label, description?, disabled? }`.
- **`<app-form-modal title description submitLabel busy dirty errors generalError (submitted) (closed)>`** + `<app-field-error field="x" />` dentro; `errors: Record<string,string[]>` (usar `fieldErrorsFrom(httpError)`); enfoca el primer campo con error (`#x`, `[name=x]` o `[data-field=x]`); Escape/fondo/Cancelar con `dirty` pide confirmación.
- **`<app-audit-drawer [open] entityType entityId title (closed)>`**: `GET /api/audit/{type}/{id}?page&per_page=10`, "Cargar más", `reload()`; fila `{ id, action, changes: {campo: [antes, después]}, actor, created_at }`.
- **`<app-status-badge status="active|inactive|pending" [label]>`**, **`<app-page-header title description>`** con acciones proyectadas en `<div actions>`.

### Pruebas
- `make web-lint`: limpio. `make web-build` (por defecto): OK.
- Unitarias: 87 pasan (18 archivos; 18 nuevas del encargo en data-table, builder, highlight, row-actions, enhanced-select, form-modal, audit-drawer y list).
- Playwright mock: 28 pasan (9 nuevas sobre `/dev/components`: paginar/tamaño/orden/refrescar, búsqueda con debounce y resaltado, vacío, conservar estado tras recargar, menú ⋮ por teclado, historial, 3 selects, modal con 422 y confirmación, capturas). `make e2e-real`: 20 pasan, 8 se saltan (las de la página de muestra).
- Capturas: `apps/web/e2e/screenshots/components-{claro,oscuro}.png`, `components-menu-{claro,oscuro}.png`, `components-select-{claro,oscuro}.png`.

### Desviaciones
- Resaltado: devuelve tramos (`highlightParts`) y la plantilla los pinta como texto con `<mark>`, en vez de escapar HTML (no hay `innerHTML`; XSS imposible por construcción, con prueba).
- Filtros `select` usan `app-enhanced-select`; los `boolean`, el mismo componente con opciones Sí/No.
- `audit-drawer` cierra también con un listener global de Escape (el foco se pierde cuando "Cargar más" desaparece).
- Sin `rowClick` en el menú ⋮ ni en la celda de acciones; `clickableRows` es un input explícito (la salida no puede saber si hay suscriptores).

### No verificado
- Contra la API real de listas y de auditoría (el backend aún no las expone): solo mock. Las filas de auditoría asumen la forma de la spec 01 §9.
- Acceso con lector de pantalla real; solo reglas de angular-eslint y pruebas de roles/foco.
