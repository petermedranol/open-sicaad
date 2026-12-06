# 03 — Spec: CRUD de usuarios e invitaciones

Contexto y decisiones: `README.md` (D3–D7, D11, D12, D15, D18). Depende de `01-spec-access-model.md` (niveles, alcance, `can_manage`, auditoría, contrato de listas) y `02-spec-shared-ui.md` (componentes). Skills: `laravel-rust`, `open-sicaad-ui`. **Este módulo es la referencia de la futura skill `open-sicaad-crud`**: mantener la estructura limpia y repetible (un handler por acción, un servicio, validación en un solo lugar, página + modal + servicio en el front).

## Esquema
| Cambio | Detalle |
|---|---|
| `users.password` | nullable (usuario invitado que aún no define contraseña). Login con `password` null = rama genérica fallida (mismo coste, hash señuelo) |
| `users.invited_at`, `users.invitation_accepted_at` | timestamptz null |
| `password_reset_tokens` | + `purpose` text (`reset` / `invitation`); la invitación vence a las 72 h, el reset a los 60 min |
| `users.deleted_at` | ya existe (soft delete) |

## Reglas
1. **Acceso por acción (D11)** sobre `settings.users`: listar/ver `reader`; crear y editar nombre `operator`; editar correo/plantel, desactivar/reactivar, reenviar invitación, enviar restablecimiento, cerrar sesiones `administrator`; eliminar/restaurar `super_admin`. `platform_admin` además opera otras instituciones (selector).
2. **Alcance y jerarquía (spec 01 §3–4)** en toda acción sobre un usuario existente: fuera de alcance → 404; `can_manage` falso → 403 `{ code: "insufficient_level" }`. Crear: el `campus_id`/`institution_id` destino debe estar en el alcance del actor.
3. **Sin auto-daño**: nadie se desactiva, elimina ni cierra todas sus sesiones desde aquí (eso es Seguridad); último `platform_admin` activo protegido.
4. **Crear** (`operator`): `name` (2–120), `email` (formato, único entre usuarios no eliminados, normalizado), `campus_id` (requerido salvo que el actor sea super_admin+ y elija "toda la institución" = null); `institution_id` solo platform_admin. Crea con `password = null`, `invited_at = now`, encola correo de invitación con enlace `${FRONTEND_URL}/accept-invitation?token=…&email=…`. Responde 201.
5. **Editar**: `operator` solo `name`; `administrator`+ también `email` y `campus_id`. Cambiar el correo: incrementa `auth_version` (cierra sesiones), y si la invitación seguía pendiente la reenvía al correo nuevo invalidando la anterior. Cambiar de plantel cierra sesiones.
6. **Desactivar/reactivar**: usa el mecanismo existente (`is_active` + trigger que cierra sesiones y audita). Reactivar no restaura sesiones.
7. **Reenviar invitación**: solo si `invitation_accepted_at` es null y el usuario está activo; invalida tokens de invitación previos. **Enviar restablecimiento**: solo si ya aceptó la invitación; reutiliza el flujo de reset existente. **Cerrar sesiones**: borra todas sus sesiones e incrementa `auth_version`.
8. **Eliminar/restaurar** (`super_admin`): soft delete (desactiva y oculta de la lista por defecto); restaurar lo deja desactivado. Filtro "Eliminados" visible solo para super_admin+.
9. **Aceptar invitación** (público, `POST /api/auth/accept-invitation`): mismas garantías que el reset (transacción con `FOR UPDATE`, token de un solo uso, respuesta genérica, política de contraseña, `invitation_accepted_at = now`, auditoría). Rate limit propio. Usuario inactivo o eliminado → respuesta genérica.
10. **Concurrencia**: toda escritura sobre un usuario en transacción con `FOR UPDATE` revalidando alcance y jerarquía (p. ej. dos admins editando, editar mientras se desactiva). Prueba de concurrencia real para "aceptar invitación dos veces" y "editar correo vs reenviar invitación".
11. **Auditoría** (lista blanca: `name`, `email`, `campus_id`, `is_active`, `deleted_at`): `created`, `updated`, `deactivated`, `reactivated`, `deleted`, `restored`, `invitation_sent`, `password_reset_sent`, `sessions_revoked`, `invitation_accepted`. `entity_type = "user"` registrado contra `settings.users`.
12. **`can` por registro**: el detalle y cada fila de la lista traen `can: { edit_name, edit_email_campus, deactivate, reactivate, resend_invitation, send_password_reset, revoke_sessions, delete, restore }` calculado en el servidor con las reglas 1–8. El front solo muestra lo que `can` permite; el backend vuelve a validar.

## Contrato HTTP
Lista con el contrato estándar (spec 01 §10). `UserRow` = `{ id, name, email, is_active, status: "active"|"inactive"|"invited"|"deleted", institution: { id, short_name }, campus: { id, code, name } | null, last_login_at, created_at, can }`.

| Método y ruta | Nivel | Éxito | Errores |
|---|---|---|---|
| GET `/api/users` | reader | lista. `search` (nombre, correo), `sort` ∈ {name, email, created_at, last_login_at}, `filter[status]` ∈ {active, inactive, invited, deleted*}, `filter[campus_id]`*, `filter[institution_id]`** | 422 |
| GET `/api/users/{id}` | reader | `{ user: UserRow }` | 404 |
| POST `/api/users` | operator | 201 `{ user: UserRow }` | 422, 404 (plantel fuera de alcance) |
| PUT `/api/users/{id}` | operator | `{ user: UserRow }` | 403 `insufficient_level`, 404, 422 |
| POST `/api/users/{id}/deactivate` · `/reactivate` | administrator | `{ user }` | 403, 404, 409 `{ code: "last_platform_admin" }` |
| POST `/api/users/{id}/invitation` | administrator | 204 | 409 `{ code: "invitation_not_pending" }` |
| POST `/api/users/{id}/password-reset` | administrator | 204 | 409 `{ code: "invitation_pending" }` |
| DELETE `/api/users/{id}/sessions` | administrator | 204 | 403, 404 |
| DELETE `/api/users/{id}` · POST `/api/users/{id}/restore` | super_admin | 204 / `{ user }` | 403, 404, 409 |
| POST `/api/auth/accept-invitation` `{ token, email, password, password_confirmation }` | público | 200 `{ message }` | 422 genérico |
| GET `/api/campuses/options` | reader en settings.users | `[ { id, code, name } ]` dentro del alcance (para selects); `?institution_id=` solo platform_admin | — |
| GET `/api/institutions/options` | platform_admin en settings.users | `[ { id, short_name, name } ]` activas (para el filtro y el campo Institución) | 403 |

`*` super_admin+ · `**` platform_admin. `{id}` fuera de alcance siempre 404.

## UI (`apps/web/src/app/features/settings/users/`)
- Ruta `/settings/users` (menú `settings.users`, ícono `users`), página full width con `app-page-header` "Usuarios" + "Nuevo usuario" (visible con `operator`+).
- `app-data-table` con `withStateKey('settings.users')`: columnas Nombre (con correo debajo, resaltado), Plantel, Estado (`app-status-badge`: Activo / Inactivo / Invitación pendiente / Eliminado), Último acceso (relativo), Alta (fecha local). Filtros: Estado, Plantel (super_admin+), Institución (platform_admin). Búsqueda "Buscar por nombre o correo…". 5 filas por defecto.
- Menú ⋮ por fila según `can`: Editar · Ver historial · Reenviar invitación | Enviar enlace de restablecimiento · Cerrar sesiones · Desactivar | Reactivar · Eliminar | Restaurar (peligrosas al final, en rojo).
- `app-form-modal` "Nuevo usuario" / "Editar usuario": Nombre, Correo, Plantel (`app-enhanced-select` con búsqueda), Institución (solo platform_admin). Campos deshabilitados según `can`. Mensaje tras crear: "Se envió la invitación a <correo>".
- Confirmaciones con `app-confirm-dialog` para desactivar, cerrar sesiones, eliminar (texto explícito de la consecuencia). Toast en cada acción. `app-audit-drawer` en "Ver historial".
- Página pública `/accept-invitation` (reutiliza la de reset con textos "Crea tu contraseña"; limpia el token de la URL igual que reset).
- Estado persistido: tabla (búsqueda, filtros, página, tamaño, orden). Prueba "cambiar → refresh → se conserva".

## Pruebas
Backend: matriz de acceso por acción y nivel (incluido 404 fuera de alcance y 403 por jerarquía), crear/editar/validaciones, cambio de correo cierra sesiones y redirige invitación, desactivar/reactivar, invitación/reset/cerrar sesiones con sus 409, soft delete/restaurar, último platform_admin, aceptar invitación (un solo uso, vencida a 72 h, genérica), `can` correcto por nivel, contrato de listas (sort/filtros/búsqueda), auditoría por acción, concurrencia real (regla 10), cobertura de rutas.
Front: unitarias de la página (acciones según `can`, modal con 422, estados), e2e reales: crear usuario → llega invitación a Mailpit → aceptarla → entrar con la cuenta nueva; editar; desactivar → no puede entrar; filtros y estado persistido tras refresh; operator no ve acciones de administrator; administrator de plantel A no ve usuarios de B.

## Entrega
`## Resultado` aquí. Al terminar esta fase, Opus extrae la skill `open-sicaad-crud` a partir de este módulo.

## Resultado (front)

**Fecha:** 2026-12-06. `apps/web`; sin commit; no se tocó `apps/api`. El backend de usuarios aún no existe: la pantalla se desarrolló y probó contra el mock del contrato exacto de esta spec (incluido `can` por fila).

### A) Adaptación a la fase 1 (verificada contra la API real)
- `/api/me`: `access_level` → `max_level: { key, name } | null` (solo para mostrar) en `core/models/api.ts`, dashboard, mock y pruebas. `institution` acepta `slug`.
- `/api/me/menus`: `MenuNode.is_self` en el modelo. Íconos nuevos registrados: `shield-alert`, `key` (más `home`, `shield`, `users`, `building`, `building-2` que ya cubría el registro). **Decisión para pantallas inexistentes:** el ítem se **muestra** y lleva a una página "Próximamente" (`features/coming-soon/coming-soon.page.ts`; rutas `settings`, `settings/accesses`, `settings/security-admin`, `platform`, `platform/institutions`), para que el menú refleje la estructura real; cuando exista cada pantalla basta con reemplazar su ruta. Sin ruta propia en el front, el ítem seguiría cayendo ahí en vez de dar un 404.
- `/api/admin/*`: el front no lo usa; sin cambios.
- `GET /api/audit/{type}/{id}`: `app-audit-drawer` ya habla el contrato de listas con la forma `{ id, action, changes, actor, created_at }`. Contra la API real solo pude comprobar que la ruta existe y responde como se espera sin acceso (403 con un usuario sin `settings.users`, 404 con un tipo desconocido); con datos reales no, porque ningún usuario del laboratorio tiene hoy `settings.users` en la base.
- `make e2e-real`: 20 pasan (las 17 de pantallas de muestra y Usuarios se saltan porque son del mock).

### B) Pantalla de Usuarios
- Archivos (`features/settings/users/`): `users.model.ts` (`UserRow`, `UserCan`, `levelRank`), `users.service.ts` (un método por endpoint de la spec), `users.page.ts` (+ `users.page.spec.ts`). Ruta `/settings/users`. `features/coming-soon/`.
- Tabla: `withStateKey('settings.users')`, 5 filas, orden por nombre; columnas Nombre (con correo debajo y resaltado), Plantel ("Toda la institución" si es `null`), Estado (Activo / Inactivo / Invitación pendiente / Eliminado), Último acceso (relativo, tooltip con fecha completa, "Nunca"), Alta (fecha local); filtro Estado (con "Eliminados" solo super_admin+) y Plantel (solo super_admin+, opciones de `GET /api/campuses/options`); tarjetas en móvil.
- Menú ⋮ según `can`: Editar, Ver historial, Reenviar invitación, Enviar enlace de restablecimiento, Reactivar, Restaurar y, en rojo al final, Cerrar sesiones, Desactivar, Eliminar. Confirmación con `app-confirm-dialog` (consecuencia explícita) para desactivar, cerrar sesiones y eliminar. Errores 409/403/404 con mensajes claros (`last_platform_admin`, `invitation_not_pending`, `invitation_pending`, `insufficient_level`).
- Modal Nuevo/Editar (`app-form-modal`): Nombre, Correo, Plantel (`app-enhanced-select`; limpiable solo para super_admin+). En edición los campos se deshabilitan según `can` y solo se envían los permitidos. 422 por campo con foco al primero; toast "Se envió la invitación a <correo>". "Nuevo usuario" solo con nivel operator o más (según `max_level`, solo para mostrar).
- `/accept-invitation` (pública, sin `guestGuard`): reutiliza la pantalla de reset con `data.mode = 'invitation'` ("Crea tu contraseña", `POST /api/auth/accept-invitation`); `token` y `email` salen de la barra igual que en reset (script de `index.html` y `ResetParamsService`).
- Mock (`environments/mock-api.ts`): directorio persistente de 24 usuarios (3 planteles, estados y niveles mezclados), alcance por plantel, `can` por nivel/jerarquía/auto-acción, validaciones 422, 409, token de invitación `valid-invite`, y los usuarios invitados que aceptan pueden iniciar sesión. Corregí de paso un fallo del mock de auditoría (ignoraba `page`).
- Cambio en `app-data-table`: el término de búsqueda ahora se persiste al instante (la petición sigue con debounce de 300 ms); antes un refresh en esos 300 ms perdía lo tecleado.

### Pruebas
- Unitarias: 96 pasan (9 nuevas de la página: acciones según `can`, "Nuevo usuario" por nivel, 422 con foco y creación con toast y refresco, edición con campos deshabilitados, confirmaciones de desactivar/eliminar, mensajes 409, filtros por nivel).
- Playwright mock: 36 pasan (+1 omitida): administrador de plantel solo ve su plantel; crear (422 por correo repetido → éxito), reenviar invitación, aceptar invitación y entrar con la cuenta nueva; editar, desactivar con confirmación y reactivar; estado de la tabla persistido tras refresh (búsqueda, filtro, tamaño, orden); capturador (operator) sin acciones de administrador; "Próximamente". Capturas: `apps/web/e2e/screenshots/users-{claro,oscuro}.png` y `users-modal-{claro,oscuro}.png`.
- `ng lint` limpio, `ng build` OK. Servicio `web` levantado de nuevo.

### Desviaciones y pendientes
- **Filtro "Institución" (platform_admin) no implementado**: el contrato no define un endpoint de opciones de instituciones; falta ese endpoint (o `GET /api/institutions/options`) y el campo Institución del modal.
- El escenario "super administrador" (filtros Plantel y Eliminados) no se cubre en Playwright porque en el mock `super@` debe enrolar 2FA antes; queda cubierto por la prueba unitaria de filtros por nivel.
- Sin verificar contra el backend real: toda la pantalla de Usuarios, el panel de historial con datos y los flujos reales con Mailpit (spec 03 §Pruebas, front).
