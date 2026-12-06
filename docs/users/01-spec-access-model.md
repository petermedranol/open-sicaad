# 01 — Spec: modelo de acceso por niveles, auditoría genérica y contrato de listas (backend)

Contexto y decisiones: `README.md` (D2, D8, D12, D15–D20). Skill: `laravel-rust`. Modifica el backend de auth existente (`docs/auth/01`, `03`); las reglas de seguridad de auth siguen vigentes salvo lo que aquí cambia.

## Esquema
| Cambio | Detalle |
|---|---|
| `access_levels` | claves y prioridad: `reader` 1 (Lectura), `operator` 2 (Capturista), `administrator` 3 (Administrador), `super_admin` 4 (Super administrador), `platform_admin` 5 (Administrador de plataforma) |
| `user_roles` | **se elimina** (D2). Migración forward-only que, antes de borrarla, convierte cada super_admin global existente en `platform_admin` en todos los menús (para no perder el acceso del lab) |
| `menus` | + `is_self` bool default false (D19); `settings.security` → `is_self = true` |
| `menus` (semilla) | `dashboard` (is_self), `settings`, `settings.security` (is_self), `settings.users`, `settings.accesses`, `platform`, `platform.institutions`. Cada uno con `route` e `icon` |
| `audit_logs` | id bigint, institution_id FK null, campus_id FK null, actor_user_id FK null, entity_type text, entity_id bigint, action text, changes jsonb (`{campo: [antes, después]}`), meta jsonb, ip inet, created_at; índices (entity_type, entity_id, created_at desc), (institution_id, created_at desc) |

## Reglas
1. **`AccessService::level(user, menu_key) -> Option<Level>`**: el menú debe existir y estar activo; luego la fila de `menu_user_access`. Sin fila → None. `is_self` → `reader` implícito.
2. **`menu.access:<menu_key>,<min_level>`** (min por defecto `reader`): 403 si `level < min`. Se elimina todo bypass por rol global.
3. **Alcance (D18)** `AccessService::scope(user, menu_key) -> Scope { institutions: All | One(id), campuses: All | One(id) | None }`:
   - `platform_admin` → All/All; `super_admin` → One(user.institution_id)/All; demás → One(institution)/One(user.campus_id). Usuario sin `campus_id` con nivel < super_admin → `campuses: None` (no ve nada).
   - Helpers: `scope.apply(query, institution_col, campus_col)` y `scope.assert(institution_id, campus_id)` → **404** si está fuera.
   - Selectores: `institution_id` (solo platform_admin) y `campus_id` (super_admin+) como parámetros validados contra el alcance; sin selector = todo lo permitido.
4. **Jerarquía (D12)** `AccessService::can_manage(actor, target, menu_key)`: falso si el nivel del target en `settings.users` o `settings.accesses` es mayor que el del actor en el `menu_key` de la operación, o si el target está fuera del alcance (en ese caso 404, no 403). Nadie se desactiva ni elimina a sí mismo. El último `platform_admin` activo no puede perder ese nivel, desactivarse ni eliminarse.
5. **2FA requerido (D15)**, en `EnsureTwoFactorSatisfied` y `GET /api/auth/verify`: requerido si el usuario tiene `platform_admin` en algún menú (siempre, no configurable) o si cumple `TWO_FACTOR_REQUIRED` (default `super_admin:*,administrator:settings.users,administrator:settings.accesses`; formato `nivel:menu|*` separado por comas). Misma lógica de "sesión actual con `two_factor_passed_at`" que ya existe.
6. **`GET /api/me`**: se quita `access_level`; se agrega `max_level { key, name }` (el mayor nivel del usuario en cualquier menú; solo para mostrar). `two_factor.required` usa la regla 5.
7. **`GET /api/me/menus`**: árbol de menús activos con `level` por menú; incluye los `is_self`; un padre aparece si tiene algún hijo visible.
8. **Auditoría (`audit::record`)**: `record(actor, entity_type, entity_id, action, before, after, fields)` guarda solo los campos de la lista blanca `fields` que cambiaron; `institution_id`/`campus_id` del registro auditado. Nunca contraseñas, hashes, tokens, secretos. Se registra en la misma transacción que el cambio.
9. **`GET /api/audit/{entity_type}/{entity_id}`**: registro de tipos auditables (`entity_type → menu_key`, p. ej. `user → settings.users`); requiere `reader` en ese menú y que el registro esté en el alcance (404 si no). Lista paginada con el contrato de listas (orden `created_at desc`), cada fila `{ id, action, changes, actor: { id, name } | null, created_at }`.
10. **Contrato de listas (D20)**: helper `ListQuery` reutilizable por todo CRUD:
    - Parámetros: `page` (≥1, default 1), `per_page` ∈ {5,10,25,50} (default 5), `search` (trim, ≤ 100, `ILIKE` escapando `%`/`_`), `sort` (lista blanca por recurso), `dir` ∈ {asc,desc}, `filter[<campo>]` (lista blanca por recurso, tipados).
    - Valor fuera de lista blanca → 422 (nunca se interpola en SQL).
    - Respuesta: `{ "data": [...], "meta": { "page", "per_page", "total", "last_page" } }`.
11. `RouteAccessCoverageTest` actualizado con las rutas nuevas.

## Rev. 2 — reglas añadidas tras la revisión de Codex (15 hallazgos, todos aceptados)
Estas reglas **prevalecen** sobre las anteriores si chocan.

12. **Prioridades** (crítico): la migración reescribe en una transacción las cinco prioridades a `reader` 10, `operator` 20, `administrator` 30, `super_admin` 40, `platform_admin` 50 (con huecos para futuros niveles) y el seeder deja de ser fuente de prioridades (solo verifica). Toda comparación es por prioridad. Prueba de la matriz completa ejecutada sobre una base con el esquema anterior migrado.
13. **Jerarquía por nivel máximo**: `can_manage` compara el nivel del actor en el menú de la operación contra el **nivel máximo del objetivo en cualquier menú**, incluidas concesiones en menús inactivos. Sustituye a la comparación limitada a `settings.users`/`settings.accesses` de la regla 4.
14. **Rutas administrativas fuera de `is_self`**: `/api/admin/auth-events` y `/api/admin/users/{user}` (hoy bajo `settings.security`) pasan al menú nuevo `settings.security-admin` ("Seguridad de la plataforma", mínimo `administrator`, alcance aplicado). `settings.security` queda solo con rutas self. La lista de rutas self es explícita (método + URI) y solo opera sobre la cuenta de la sesión.
15. **Traslados**: cambiar `institution_id`/`campus_id` de un usuario exige que origen **y** destino estén en el alcance del actor (leídos de la base dentro de la transacción), que el plantel pertenezca a la institución, y que nadie se traslade a sí mismo. Mover a otra institución solo `platform_admin`.
16. **Institución obligatoria**: `users.institution_id` NOT NULL (los platform_admin pertenecen a la institución de arranque); check de que `campus_id` pertenece a `institution_id`. Alcance sin concesión en el menú o sin datos suficientes = **vacío** (cero filas, 404), nunca "sin filtro".
17. **2FA sobre concesiones persistidas**: la obligación de 2FA se calcula sobre todas las filas de `menu_user_access` del usuario, **aunque el menú esté inactivo**. `TWO_FACTOR_REQUIRED` se valida al arrancar (formato, niveles y menús existentes; si es inválido la API no arranca). Un error de consulta = denegar.
18. **Contexto de acceso único por petición**: un `AccessContext` se carga una vez (una consulta) y lo usan 2FA, `menu.access` y alcance; las escrituras vuelven a validar dentro de su transacción con `FOR UPDATE`.
19. **Última administración efectiva**: siempre debe quedar al menos un usuario activo con `platform_admin` en `settings.accesses` **y** en `platform.institutions`. Toda operación que pueda romperlo (quitar concesiones, desactivar, eliminar, trasladar) toma `pg_advisory_xact_lock(<constante>)` y verifica dentro de la transacción. Prueba de concurrencia real con dos transacciones sobre cuentas distintas.
20. **Arranque**: `open-sicaad:create-platform-admin` solo funciona si no existe ningún platform_admin; crea de forma atómica (transacción + advisory lock) la primera institución si falta, el usuario y todas sus concesiones. Platform admins adicionales solo desde la UI. Reintentar tras un fallo deja el sistema consistente.
21. **Migración de `user_roles`** en este orden: catálogo de niveles y menús → backfill transaccional (`ON CONFLICT (user_id, menu_id) DO UPDATE SET access_level_id = <el de mayor prioridad>`) → verificación (abortar si algún super_admin global quedó sin `platform_admin`) → copia a `user_roles_archive` → retirar en el mismo cambio todo código que lea `user_roles` (login, sesiones, seed, create-admin) → `DROP TABLE user_roles RESTRICT`.
22. **Historial con alcance histórico**: cada fila de `audit_logs` guarda el `institution_id`/`campus_id` vigentes al momento del evento; el endpoint filtra filas **y total** por el alcance del lector sobre esos valores guardados. Un evento de traslado guarda origen y destino y solo lo ve quien tenga alcance sobre ambos.
23. **Auditoría estricta**: listas blancas tipadas por entidad y acción para `changes` **y** `meta`. Si el registro de auditoría falla, la transacción completa se revierte (sin "best effort").
24. **Listas sin inyección**: búsqueda, filtros, selectores y paginación siempre como parámetros enlazados; columna y dirección de orden resueltas a fragmentos SQL fijos desde la lista blanca; el escape de `ILIKE` cubre `%`, `_` y el propio carácter de escape; el alcance se aplica igual a resultados y total.
25. **Cobertura de rutas por política efectiva**: la prueba declara por ruta su clase y, si es protegida, **menú y nivel mínimo esperados**, y falla si no coinciden. `/api/auth/verify` se clasifica como protegida por 2FA (prueba de 403 sin 2FA). Pruebas del historial: tipo desconocido 404, menú y mínimo por tipo, fuera de alcance 404.
26. **Perfiles (para la spec 04)**: aplicar un perfil calcula en el servidor el cambio completo (altas, cambios y bajas); cada uno exige que el actor tenga en ese menú un nivel ≥ al anterior y al nuevo; "Reemplazar" nunca da de baja concesiones de menús que el actor no administra; la vista previa se recalcula al confirmar.

## Contrato HTTP (cambios)
| Método y ruta | Acceso | Éxito |
|---|---|---|
| GET `/api/me` | self | `{ user, max_level, institution, campus, two_factor }` |
| GET `/api/me/menus` | self | `[ { key, label, icon, route, level, is_self, children } ]` |
| GET `/api/audit/{entity_type}/{entity_id}` | reader en el menú del tipo | contrato de listas |

## Datos iniciales (lab)
`open-sicaad:seed-demo` actualizado: `admin@` → `platform_admin` en todos los menús; `administrator@` → `administrator` en `settings.users` y `settings.accesses`, plantel A; `reader@` → `reader` en `settings.users`; `reader.b@` → plantel B. Comando `open-sicaad:create-platform-admin {--email=} {--name=} {--institution=}` (idempotente; reemplaza a `create-admin`).

## Pruebas
Matriz de `menu.access` (cada nivel contra cada mínimo; menú inactivo; sin fila); alcance (los tres casos + sin campus; 404 fuera; selectores inválidos 422/404); `can_manage` (nivel mayor, fuera de alcance, a sí mismo, último platform_admin); 2FA requerido por cada combinación de D15 y por `TWO_FACTOR_REQUIRED` personalizado; `/api/me` y `/api/me/menus` (is_self, padres sin hijos visibles ocultos); auditoría (solo campos cambiados, lista blanca, sin secretos, misma transacción: si el cambio falla no queda registro); `ListQuery` (límites, `per_page` inválido, sort/filter fuera de lista 422, escape de `%`); migración de `user_roles` conserva el acceso del admin del lab; cobertura de rutas.

## Entrega
`## Resultado` aquí. Ajustes necesarios del front por el cambio de `/api/me` (`access_level` → `max_level`) se listan para el agente del front; no editar `apps/web`.

## Resultado

Implementado en `apps/api` (2026-12-06). `make test-api`: **104 pasan, 0 fallan** (antes 66; 18 binarios de prueba); `cargo clippy --all-targets` y `cargo fmt` limpios; `make smoke` OK; `make e2e-real`: 20 pasan, 8 omitidas (`components.spec`, solo mock), 0 fallan. La base viva del laboratorio se migró con `make api-rebuild` (admin@ y super@ quedaron `platform_admin` en los 8 menús; `user_roles_archive` con 13 filas).

### Qué se construyó
- Migración `2026_12_07_000001_access_model_audit_logs` (una transacción, orden de la regla 21): prioridades 10–50 y `platform_admin`; `menus.is_self` + los 8 menús; backfill; verificación; `user_roles_archive`; `users.institution_id NOT NULL`; `DROP TABLE user_roles RESTRICT`; `audit_logs`. El seeder (`auth/seed.rs::reference_data`) solo verifica.
- `auth/access.rs`: `AccessContext` (una consulta por petición, memoizado con `#[laravel::once]`), `level`, `allows`, `scope`/`Scope` (`sql` con placeholders, `assert`, `select` para selectores), `can_manage`/`target`, 2FA por concesiones persistidas y `TWO_FACTOR_REQUIRED` (validado al arrancar en `boot.rs`).
- `auth/accounts.rs`: `set_active`, `soft_delete`, `transfer`, `set_grant`/`revoke_grant` con jerarquía, alcance, `pg_advisory_xact_lock` y auditoría en la misma transacción. `auth/bootstrap.rs` + comando `open-sicaad:create-platform-admin` (reemplaza `create-admin`).
- `audit.rs` (`audit::record`, listas blancas tipadas por entidad/acción) y `GET /api/audit/{entity_type}/{entity_id}`; `http/list.rs` (`ListQuery`, `selectors`); middleware, `/api/me`, `/api/me/menus`, rutas `admin` y semillas (`seed-demo`, `seed-e2e`, `scripts/seed-e2e-extra.sql`) actualizados; `TWO_FACTOR_REQUIRED` en `docker-compose.yml`.

### Reglas → prueba (`apps/api/tests`)
| Regla | Prueba |
|---|---|
| 1 | `access::level_requires_an_active_existing_menu_and_a_grant_and_self_menus_imply_reader` |
| 2 | `access::menu_access_matrix_every_level_against_every_minimum`, `access::menu_access_over_http_denies_by_default_and_has_no_global_role_bypass` |
| 3 | `access::scope_has_the_three_cases_plus_no_campus_and_no_grant_is_empty`, `scope_sql_binds_values_…`, `selectors_are_validated_against_the_scope`, `list::selectors_are_positive_integers_…` |
| 4, 13 | `access::can_manage_compares_with_the_targets_maximum_level_anywhere`; `accounts::deactivate_and_reactivate_respect_scope_hierarchy_and_never_self`, `…soft_delete…` |
| 5, 17 | `access::two_factor_is_required_for_each_combination_of_d15`, `two_factor_counts_grants_on_inactive_menus`, `a_query_error_while_loading_access_denies`; `two_factor_config::*` (regla personalizada, validación y negativa a arrancar) |
| 6, 7 | `me_menus::*` |
| 8, 23 | `audit_log::record_keeps_only_changed_…`, `the_whitelists_are_strict_typed_…`, `a_rejected_record_leaves_nothing_…`; `concurrency_access` (cambio y auditoría se confirman o revierten juntos, conexiones reales) |
| 9, 22, 25 (historial) | `audit_log::history_endpoint_follows_the_list_contract_and_the_type_menu`, `history_is_filtered_by_the_stored_scope_and_a_transfer_needs_both_ends` |
| 10, 24 | `list::*` (whitelists, 422, escape de `%`/`_`/`\`, inyección, total con alcance, orden estable) |
| 11, 14, 25 | `route_access_coverage::*` (lista explícita; política efectiva por HTTP: mínimo pasa, un nivel menos / otro menú / sin 2FA no; `/api/auth/verify` 403 sin 2FA) |
| 12, 21 | `migration::the_access_model_migration_keeps_the_labs_access_on_a_legacy_database` (base con las 6 migraciones anteriores y datos reales, prioridades 1–4 y 10–40, matriz completa después) |
| 15 | `accounts::transfers_need_origin_and_destination_in_scope_and_a_coherent_target` |
| 16 | `access::users_need_an_institution_and_the_campus_must_belong_to_it`, `scope_has_…no_grant_is_empty` |
| 18 | `access::the_access_context_is_loaded_once_per_request_and_writes_reload_it`, `accounts::writes_do_not_trust_a_stale_access_context` |
| 19 | `accounts::the_last_effective_platform_admin_…` y, con conexiones reales, `concurrency_access` (3 escenarios x 6 rondas) |
| 20 | `bootstrap::*` y `concurrency_access` (dos arranques a la vez; fallo inyectado tras la institución y tras el usuario; reintento) |
| 26 | **Pendiente de la spec 04** (perfiles): solo documentada. `accounts::set_grant` ya aplica la parte por concesión (nivel del actor >= anterior y nuevo, D12). |

Verificado que las pruebas de concurrencia FALLAN sin la protección: sin `lock_admin()` falla `ronda 0 escenario 1: [Done, Done]`; sin el bloqueo de arranque falla `(2, 0)` en vez de `(1, 1)`. Restauradas.

### Desviaciones
1. `audit::record` recibe un `Record { .. }` (no 7 argumentos); `institution_id`/`campus_id` y el origen del traslado salen de `before`/`after`. `audit_logs` añade `origin_institution_id`/`origin_campus_id` (regla 22) y el historial devuelve también `meta` (necesario para `access`: dice el menú).
2. Historial: filas y total filtrados por el alcance guardado (regla 22). 404 solo si no hay filas visibles y el registro actual está fuera de alcance o no existe; si es visible y sin eventos, 200 vacío.
3. "Administración efectiva" exige además menús activos; una operación solo se bloquea si EMPEORA la situación (así el laboratorio sin platform_admin no se paraliza).
4. `TWO_FACTOR_REQUIRED`: los menús solo se comprueban si la base ya tiene `menus.is_self` (si no, `migrate` no podría correr nunca).
5. Backfill: super_admin global -> `platform_admin` en todos los menús; super_admin con institución -> `super_admin` en todos; el resto conserva sus concesiones (la etiqueta del rol retirado queda en `user_roles_archive`). Las prioridades reales del laboratorio eran 10–40 (no 1–4); la migración cubre ambas.
6. Regla 25: `route:list` no expone los parámetros de `menu_access`, así que la política se verifica por HTTP, no leyendo middleware.
7. Los eventos de `auth_events` siguen siendo "best effort" (spec 01 auth); la regla 23 estricta aplica a `audit_logs`.
8. `accounts::*`, `ListQuery`, `selectors` y `Scope::select` son la capa de dominio para las specs 03/04: aún no hay rutas que los usen salvo el historial.

### Riesgos
- Las escrituras bloquean la fila del objetivo y releen al actor, pero no bloquean la fila del actor: la regla 18 concurrente (revocar al actor mientras opera) solo está probada de forma funcional.
- `lock_admin` serializa todas las desactivaciones/eliminaciones/cambios de concesión (poco frecuentes).
- Tras la migración, `admin@`/`super@` del laboratorio exigen 2FA (platform_admin) como indica D15.

### Cambios que necesita el front (no se tocó `apps/web`)
- `GET /api/me`: `access_level` desaparece; ahora `max_level { key, name } | null`. `two_factor.required` usa la regla 5.
- `GET /api/me/menus`: cada nodo trae `is_self`; los menús `is_self` llevan `level: "reader"` sin concesión; menús nuevos (`settings.security-admin`, `settings.users`, `settings.accesses`, `platform`, `platform.institutions`).
- `GET /api/admin/auth-events` y `GET /api/admin/users/{user}` pasan a `settings.security-admin` (administrator). `settings.security` queda solo con rutas self.
- Nuevo `GET /api/audit/{entity_type}/{entity_id}` (contrato de listas; 404 tipo desconocido / fuera de alcance).
- Comando `open-sicaad:create-admin` -> `open-sicaad:create-platform-admin`.

### Correcciones Codex (fase 1, segunda revisión)
Aceptadas 1–15 (la 26 sigue en spec 04). Migración nueva `2026_12_07_000002_security_admin_grants_and_auth_events_scope`; `..._000001` endurecida (2 y 6).

| # | Corrección | Prueba |
|---|---|---|
| 1 | `accounts::*`: `begin_guarded`, filas de actor y objetivo `FOR UPDATE` por id ascendente y revalidación con ellas bloqueadas (actor activo, `auth_version` de sesión, 2FA, nivel mínimo, alcance, jerarquía). `Actor::from_session`/`trusted` | `concurrency_access` (actor degradado / credenciales cambiadas / nueva concesión que exige 2FA mientras opera -> `Forbidden`; falla sin el bloqueo de la fila del actor: `ronda 0 escenario 0`) |
| 2 | La migración aborta (y revierte entera) si hay niveles fuera de los 5 conocidos, con mensaje claro | `migration` (nivel `observador` prioridad 0) |
| 3 | `boot::check_two_factor_rules`: sin poder leer el catálogo (base caída, sin migrar) o con menú inexistente, la API no arranca; solo `migrate*`/`db:*` y el entorno de pruebas son tolerantes | `two_factor_config::an_unvalidatable_catalog_refuses_to_boot_unless_migrating` |
| 4 | `seed-demo` y `seed-e2e` solo con `APP_ENV` local (o testing), en transacción con `lock_admin`; no tocan cuentas `platform_admin`; `seed-demo` no crea `admin@` si ya hay un platform_admin | `bootstrap::seeds_never_create_or_touch_…` |
| 5 | `..._000002` copia a `settings.security-admin` el nivel (administrator o más) que había en `settings.security` | `migration` (HTTP 200 del admin legacy) |
| 6 | Usuarios con institución nula: la toman de su plantel; plantel inexistente se quita; el resto, institución de arranque. Un super_admin con plantel ya no cuenta como "global" | `migration` (`orphan@`, `ghost@`) |
| 7 | Error al cargar `AccessContext` = 403 inmediato, también con 2FA satisfecho | `access::a_query_error_while_loading_access_denies_even_with_two_factor_satisfied` |
| 8 | `SET LOCAL lock_timeout` (5 s) y `statement_timeout` (15 s) en las transacciones con bloqueo; al vencer `Outcome::Busy` (`status()` = 503). `ACCOUNTS_LOCK_TIMEOUT_MS`/`ACCOUNTS_STATEMENT_TIMEOUT_MS` | `concurrency_access::lock_waits_are_bounded_and_retryable` (falla sin el `SET LOCAL`: `Done` en vez de `Busy`) |
| 9 | `Scope::select`: `institution_id` solo platform_admin, `campus_id` solo super_admin+; nivel insuficiente = 422; el historial los acepta y valida | `access::selectors_…`, `audit_log::history_selectors_search_and_page_limits_over_http` |
| 10 | `scope()` exige concesión persistida: los menús `is_self` dan visibilidad, nunca alcance | `access::self_menus_give_visibility_but_no_data_scope` |
| 11 | Traslado: destino inexistente, incoherente o fuera de alcance = 404 para todos | `accounts::transfers_…` |
| 12 | `transferred` exige origen y destino completos (`institution_id`, `campus_id`); si no, `Err` y rollback; el historial exige origen para esa acción | `audit_log::a_transfer_event_needs_both_complete_ends` |
| 13 | `auth_events.institution_id/campus_id` guardados al momento del evento (trigger) y filtro histórico en `/api/admin/auth-events` | `accounts::auth_events_keep_the_scope_at_the_time_of_the_event` |
| 14 | Historial: 404 uniforme cuando no hay filas visibles (decidido antes de filtros/paginación); con filas, un filtro sin coincidencias da 200 vacío | `audit_log::history_is_filtered_…` |
| 15 | Historial: `search` -> 422; `page` con tope documentado `PAGE_MAX` = 1 000 000 (422 por encima) | `audit_log::history_selectors_search_…`, `list::parameters_are_validated_…` |

Descartadas, documentadas:
- **`before > after`**: `would_empty_admins` solo bloquea si la operación empeora una administración efectiva que existía; si ya había cero (instalación incompleta) no se bloquea nada que no la empeore. Es una desviación declarada (3 arriba).
- **Regla 26**: pendiente de la spec 04.
- **Hijo activo bajo un padre inactivo**: no aparece en `/api/me/menus` por diseño (un menú inactivo oculta su rama); el permiso por ruta sí sigue vigente.

Desviación nueva: las semillas aceptan `APP_ENV=testing` además de `local` (las pruebas las ejecutan). La migración `..._000001` se editó (2 y 6) porque en este laboratorio ya estaba aplicada y la fase no se ha publicado; `..._000002` aplica sobre ella.
