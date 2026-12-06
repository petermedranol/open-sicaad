# Acceso por niveles, auditoría y listas (base de todo CRUD) + trucos del framework

Rutas relativas a `apps/api/`. Fuente de reglas: `docs/users/01-spec-access-model.md` (Rev. 2 prevalece).

## 1. Piezas reutilizables

### AccessContext (`src/auth/access.rs`)
- `access::current(user_id)` devuelve `Arc<AccessContext>`, cargado con UNA consulta por petición (memoizado con `#[laravel::once]`). Lo usan `ensure_two_factor_satisfied`, `menu_access` y los handlers. Para escrituras NO te fíes de él: usa `AccessContext::load(id)` dentro de tu transacción.
- `ctx.level(menu)` (menú activo + fila; `is_self` da `reader` implícito), `ctx.allows(menu, min_level)`, `ctx.max_level()`, `ctx.two_factor_required(reglas)`. Toda comparación es por prioridad (reader 10 … platform_admin 50), nunca por nombre.
- Un error al cargar el contexto = denegar (ver `http/middleware/mod.rs`).

### Alcance (`Scope`, mismo archivo)
- `ctx.scope(menu_key)` -> `Scope { institutions: All|One|None, campuses: All|One|None }`; sin concesión PERSISTIDA o sin datos = `Scope::EMPTY` (cero filas, nunca "sin filtro"). Los menús `is_self` dan visibilidad (`level`, `reader` implícito), NUNCA alcance de datos.
- `scope.assert(institution_id, campus_id)?` -> 404 fuera de alcance; `scope.allows(..)` -> bool.
- `scope.sql("u.institution_id", "u.campus_id", &mut binds)` devuelve un fragmento con `$n` y llena `binds` (`Bind::Int|Text|Bool`). Columnas fijas del código, valores siempre enlazados.
- Selectores: `http::list::selectors(query)` (422 si mal formados) y `scope.select(inst, campus).await?`: `institution_id` solo con alcance de instituciones `All` (platform_admin) y `campus_id` solo con planteles `All` (super_admin+); con nivel insuficiente, aunque sea el propio id = `Invalid` (422); suficiente pero fuera/inexistente = `OutOfScope` (404). Usa `list::selector_error`. Ejemplo de uso del alcance: `http/handlers/admin.rs`.

### can_manage (`src/auth/access.rs`)
`access::target(id)` lee al objetivo (institución, plantel, prioridad máxima en CUALQUIER menú, también inactivos); `can_manage(&ctx, &target, menu)` -> `Allowed | NotFound | Forbidden`.

### accounts::* (`src/auth/accounts.rs`)
`set_active`, `soft_delete`, `transfer`, `set_grant`, `revoke_grant` (`Actor` -> `Outcome`). `Actor::from_session(&user, &session, ip)` en HTTP (lleva `auth_version` y `two_factor_passed` de la sesión); `Actor::trusted(id)` en comandos/pruebas (sin sesión: no se comprueban versión ni 2FA de sesión). Cada una, DENTRO de una transacción: `begin_guarded()` (`SET LOCAL lock_timeout/statement_timeout`, env `ACCOUNTS_LOCK_TIMEOUT_MS`/`ACCOUNTS_STATEMENT_TIMEOUT_MS`, + `lock_admin()`), filas de actor y objetivo con `FOR UPDATE` en orden ascendente de id (`prepare`), y con ellas bloqueadas se revalida el actor: activo, `auth_version`, 2FA, nivel mínimo de la acción (administrator; super_admin para eliminar), alcance y jerarquía; audita en la misma transacción. Mapeo: `Outcome::status()` (`NotFound`=404, `Forbidden`/`SelfAction`=403, `LastEffectiveAdmin`=409, `Invalid`=422, `Busy`=503 reintentable). Traslado: destino inexistente/incoherente/fuera de alcance = misma respuesta 404.
- `lock_admin()` = `pg_advisory_xact_lock(ADMIN_LOCK)`. Toda operación que pueda quitar administración efectiva (platform_admin en `settings.accesses` Y `platform.institutions`) debe tomarlo y verificar con `would_empty_admins(excluded, revoked)` dentro de la transacción. Arranque: `src/auth/bootstrap.rs` (`BOOTSTRAP_LOCK`, `FailAt` para inyectar fallos en pruebas).

### audit::record (`src/audit.rs`, no confundir con `src/auth/audit.rs`)
```rust
audit::record(Record { actor, entity_type: "user", entity_id, action: "updated",
    before: &before, after: &after, fields: &["name"], meta: Value::Null, ip }).await?;
```
- Guarda solo los `fields` que cambiaron como `{campo: [antes, después]}`; `institution_id`/`campus_id` (y el origen si difieren) salen de `before`/`after`.
- Listas blancas TIPADAS por entidad y acción en `ENTITIES` (`ActionSpec.changes/meta`, `Kind::Text(n)|Int|Bool`). Campo/clave/tipo fuera de lista = `Err` (y como va dentro de la transacción, la revierte). Entidad nueva: añade su `EntitySpec` con `menu_key` (lo usa el historial).
- `transferred` exige origen y destino completos (`institution_id` y `campus_id`, este puede ser null) o `Err`. Historial: `http/handlers/audit_log.rs` (filtra por el alcance GUARDADO en la fila; 404 uniforme si no hay filas visibles ANTES de filtros y paginación; no admite `search` (422); acepta selectores). `auth_events` también guarda `institution_id`/`campus_id` al momento del evento (trigger `auth_events_fill_scope`) y `/api/admin/auth-events` filtra por ellos.

### ListQuery (`src/http/list.rs`)
`page` se valida contra `PAGE_MAX` (1 000 000; 422 si lo supera). Define un `const SPEC: ListSpec` (select/from, `sorts` con fragmentos SQL fijos, `default_sort`, `tiebreak`, `search_columns`, `filters` tipados), `ListQuery::parse(request.uri().query().unwrap_or(""), &SPEC)` (Err -> `list::invalid(e)` = 422), `list.run(&SPEC, scope_sql, binds).await?` -> `(rows, total)`, `list.envelope(data, total)` -> `{data, meta}`. Ejemplo completo: `audit_log.rs`; pruebas: `tests/list.rs`.

### Clasificación de rutas (`tests/route_access_coverage.rs`)
Ruta nueva: añádela a `PUBLIC`, `SELF` o `PROTECTED`. En `PROTECTED` declara `Menu::None` (solo 2FA), `Menu::Fixed(menu, min)` o `Menu::PerEntity` (el handler decide). La prueba `protected_routes_enforce_…` verifica la política EFECTIVA por HTTP (mínimo pasa, un nivel menos / otro menú / sin 2FA no). Las rutas `self` (`/api/me/*`) nunca usan menú ni 2FA.

## 2. Trucos del framework (no estaban documentados aquí)
- **Memoización por petición**: `#[laravel::once] pub async fn f(id: i64) -> laravel::Result<Arc<T>>` (args propios y `Hash`; resultado `Clone`, usa `Arc`). En una prueba con `Application` el caché dura TODA la prueba: para ver cambios usa la carga sin memoizar (`AccessContext::load`).
- **SQL dinámico**: `db::query!` solo acepta literal, y `{x}` SIEMPRE enlaza un parámetro (`db::query!("{sql}")` NO ejecuta `sql`; falla en silencio). Para SQL armado: `db::default_connection()?.query(laravel::db::sqlx::AssertSqlSafe(format!(..)))` con `$1..$n` y `.bind(valor)`; `AssertSqlSafe` solo con fragmentos fijos de tu código, nunca de la petición. Participa en la transacción de la prueba (`list.rs`, `handlers/admin.rs`).
- **Probar una migración de datos sobre el esquema anterior**: copia congelada de las migraciones previas en `tests/legacy_migrations/`; `laravel::db::migrations!(fn legacy = "tests/legacy_migrations")`; app mínima `Application::configure().for_testing(..).with_migrations(legacy())` (`with_migrations` SUMA, no reemplaza: no uses `app::configure()`); `legacy.command("migrate:fresh --force")`, siembra con `legacy.scope(async || ..)`, y luego `app.command("migrate --force")` con la app completa sobre la misma BD aparte. Ver `tests/migration.rs`.
- **Arranque**: `.booted(..)` (en `src/app.rs`) corre también en `migrate` y demás comandos: lo que valides contra la BD debe tolerar `migrate*`/`db:*` y el entorno de pruebas con base vacía, pero en modo servidor un catálogo ilegible = NO arrancar (`boot::validate_against_catalog`, pura y probada). Un arranque inválido hace panic en pruebas con `#[laravel::test]`; para esperar el error usa `builder.create().boot().await.is_err()`. Variante de entorno: `app::testing::configure().with_env(k, v).create()` (`tests/two_factor_config.rs`).
- **Params y query string**: varios parámetros de ruta: `Params((a, b)): Params<(String, i64)>` (`audit_log.rs`). No hay helper para `filter[x]=..`: se lee `request.uri().query()` y se parsea a mano (`list::parse_pairs`, decodifica `%` y `+`).
- **Límites**: `route:list --json -v` no expone los parámetros de `menu_access`, solo su nombre: la política se prueba por HTTP. `app.command(..).output()` no incluye `console.info` (sí `console.line`); para idempotencia comprueba el efecto en la BD.
- **DDL transaccional en pruebas**: `db::query!("ALTER TABLE menus RENAME TO x").statement().await?` dentro de una prueba normal simula fallos de consulta y se deshace sola (`tests/access.rs::a_query_error_while_loading_access_denies`). Un error SQL aborta la transacción de la prueba: ponlo como última sentencia. Concurrencia/rollback reales: BD aparte y UNA sola función `#[laravel::test(app=..)]` (`tests/concurrency_access.rs`).
- **Semillas/comandos que tocan concesiones**: solo `APP_ENV` local/testing, dentro de `db::transaction` + `accounts::begin_guarded()`, y nunca borran/modifican cuentas con `platform_admin` (`console/seed_e2e.rs`, `seed_demo.rs`). El `console.info` dentro de la transacción no sale por `output()`: junta mensajes y emítelos tras el commit.
- **Migraciones con datos legacy**: aborta con mensaje claro ante datos que no sabes reubicar (niveles desconocidos) en vez de "arreglarlos"; deriva instituciones desde el plantel; mantén los cambios de la fase en migraciones nuevas si ya corrieron en tu BD (`..._000002_security_admin_grants_and_auth_events_scope.rs`).
- **Concurrencia entre actores**: para que el bloqueo consultivo sea lo que se prueba, usa actores DISTINTOS (si comparten fila de actor, `FOR UPDATE` ya serializa). Para ordenar carreras sin sleeps frágiles: una transacción "holder" (`users::lock` + cambio + `tokio::time::sleep`) y la operación arrancando unos ms después en `tokio::join!` (`tests/concurrency_access.rs`).
