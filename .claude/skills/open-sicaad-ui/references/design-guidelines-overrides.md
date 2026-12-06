# Overrides de `web-design-guidelines` para Open SICAAD

La skill `.claude/skills/web-design-guidelines` (Vercel, `references/command.md`) revisa UI pensando en React/Next. Úsala para auditar, pero aplica estos overrides; ante conflicto, gana este documento.

## Mapeo a Angular
| Regla (React/Next) | En Open SICAAD |
|---|---|
| `onClick`, `onChange`, `onKeyDown` | `(click)`, `(input)`, `(change)`, `(keydown)` en plantilla |
| `useState/useEffect/useMemo` | `signal`, `effect`, `computed` |
| Props/`className` | `input()`, `[class]`/`[class.x]`, clases Tailwind |
| `<Link>` / navegación | `routerLink` / `Router.navigate`; enlaces reales para navegación (no `button`/`div` con click) |
| Server Components, hidratación, `suppressHydrationWarning` | No aplica: SPA sin SSR. Ignorar reglas de hidratación; el tema inicial se aplica con el script de `index.html` para evitar parpadeo |
| `next/image`, `next/font` | `<img>` con `width/height` o `loading="lazy"`; sin fuentes externas (fuente del sistema) |
| Estado en URL (filtros, tabs) | Útil en listados compartibles: `queryParams`; el estado personal va a `PreferencesService` |
| Formularios controlados React | Signals + `(input)`; `autocomplete`, `name`, `type`/`inputmode` correctos; no bloquear pegado |
| `aria-live` para toasts | Ya en `toast-container` (`aria-live="polite"`) |
Se mantienen tal cual: foco visible (`:focus-visible`), `prefers-reduced-motion`, áreas táctiles ≥ 24–44 px, contraste, `label` asociado, estados vacío/carga/error, `tabular-nums`, no `transition: all`, imágenes con dimensiones, listas grandes virtualizadas (CDK `cdk-virtual-scroll` si pasan de ~100 filas).

## Idioma y estilo de texto
- **Todo texto de UI en español**; código, claves e identificadores en inglés.
- **Se reemplaza "Title Case (Chicago)"** de las guías por **mayúscula inicial en español**: solo la primera palabra (y nombres propios/siglas) en mayúscula. Correcto: "Cambiar contraseña", "Sesiones activas", "Cerrar todas las demás". Incorrecto: "Cambiar Contraseña".
- **Tú, no usted** (es lo que ya usa la app): "Tu sesión expiró", "Ingresa con tu correo institucional", "Inicia sesión de nuevo", "Confirma tu contraseña". Imperativo en segunda persona del singular; sin "usted", sin "por favor" innecesario.
- Botones: verbo + objeto, específicos ("Guardar cambios", "Cerrar sesiones"), no "Aceptar/OK". Acciones destructivas nombran lo que hacen.
- Errores: qué pasó + qué hacer, sin culpar ("No se pudo conectar con el servidor. Intenta de nuevo."). Mensajes del backend de auth se muestran tal cual (son genéricos a propósito).
- Puntos suspensivos Unicode (`…`), comillas tipográficas, números con `Intl` es-MX, fechas relativas con `shared/ui/relative-time.ts` (tooltip con fecha completa).
- `<title>` por ruta: "Pantalla · Open SICAAD".

## Salida de la revisión
Formato terso `archivo:línea` de la skill; marcar como "N/A (Angular/SPA)" las reglas de React/Next descartadas en vez de reportarlas como fallos.
