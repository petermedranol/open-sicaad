# Reglas de UI (frontend Open SICAAD)

Temas daisyUI en `apps/web/src/styles.css`: `open-sicaad` (claro, default) y `open-sicaad-dark`. Tailwind 4 + daisyUI 5; íconos solo lucide (`@ng-icons/lucide`).

## Paleta
| Uso | Claro | Oscuro |
|---|---|---|
| primary (acciones, enlaces, foco) | `#1A73E8` | `#8AB4F8` |
| secondary | `#174EA6` | `#AECBFA` |
| accent (tintes azules) | `#8AB4F8` | `#8AB4F8` |
| base-100 (cards, topbar, sidebar) | `#FFFFFF` | `#202124` |
| base-200 (fondo de página) | `#F8F9FA` | `#292A2D` |
| base-300 (rellenos suaves, hover) | `#F1F3F4` | `#35363A` |
| texto (base-content) | `#202124` | `#E8EAED` |
| borde (`border-line`, `.surface-card`) | `#DADCE0` | `#46484D` |
| success / warning / error | `#1E8E3E` / `#F9AB00` / `#D93025` | versiones claras (`#81C995` / `#FDD663` / `#F28B82`) |

## Cuándo usar cada color (70/20/10)
- **70 % neutros**: fondos, texto, bordes (base-*).
- **20 % tintes azules**: estados activos del menú, badges `soft`, avisos informativos (`alert-soft`).
- **10 % azul saturado**: un solo botón principal por vista (`btn-primary`), enlaces y foco.
- Success/warning/error **solo para estados** y siempre con ícono o texto, nunca como único indicador.
- Sin degradados en superficies.

## Componentes
- **Cards**: `.surface-card` (base-100, borde `#DADCE0`, sombra mínima). Páginas a todo el ancho.
- **Botones**: `btn btn-primary` para la acción principal; `btn` / `btn-outline` secundarias; `btn-ghost` terciarias; `btn-error` solo para acciones destructivas dentro de un modal de confirmación.
- **Formularios**: `label` asociado con `for`, ícono lucide opcional en el label, `input input-bordered w-full`; contraseñas con `app-password-input` (mostrar/ocultar).
- **Tablas**: `table table-sm` dentro de `overflow-x-auto`; acciones por fila como `btn btn-xs btn-ghost`; encabezado de acciones con `sr-only`.
- **Avisos**: toasts (`ToastService`) y `alert alert-soft`; nunca `alert()`/`confirm()`/`prompt()` nativos (usar `app-confirm-dialog`).
- **Accesibilidad**: foco visible (`:focus-visible`), todo navegable con teclado, modales con trampa de foco (CDK).

## Estado de la interfaz
Convención: **todo estado de UI se persiste siempre** (sidebar colapsado, grupos abiertos, tema, y a futuro columnas, filtros, orden, favoritos). Nada de estado suelto en `localStorage` ni en signals sin guardar.
- Un solo servicio: `core/services/preferences.service.ts` (`get<T>(key, default)` reactivo y `set(key, value)`). Claves actuales: `sidebar.collapsed`, `sidebar.expandedGroups`, `theme`.
- Capa 1, local e inmediata: `localStorage` `open-sicaad:prefs:<userId>` (`guest` antes del login, solo tema). Cada cambio se escribe al momento; si `localStorage` falla la app sigue.
- Capa 2, servidor: `GET/PUT /api/me/preferences` (`{ preferences, updated_at }`, ≤ 16 KB). Al entrar (después de `/api/me`, antes de pintar el shell) gana el más reciente por `updated_at`. Se sube con debounce de 10 s y antes del POST de logout (timeout ~2 s; si falla, se cierra sesión igual).
- Varias pestañas: el evento `storage` de la clave actualiza los signals (independiente del canal de auth).
- Un componente nuevo que tenga estado de UI usa `prefs.get/set` con una clave con prefijo de su módulo (p. ej. `alumnos.tabla.columnas`).
