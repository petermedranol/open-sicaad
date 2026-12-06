# Recetas (todas con ejemplo real del repo)

Rutas relativas a `apps/api/`.

## 1. Nueva ruta autenticada
1. Handler en `src/http/handlers/<recurso>.rs` (declarado en `handlers/mod.rs`). Firma típica (ver `handlers/me.rs`):
   `pub async fn show(auth: Auth<AuthUser>, session: Session, request: Request) -> laravel::Result<Response>`.
   Orden de extractores: `Request` y cuerpos van SIEMPRE al final; `Params(..)` antes.
2. Usuario: `let user = auth.user().await?.or_abort(401)?;`.
3. Cuerpo: `#[laravel::input] struct X { campo: Option<String> }` + `request.parse::<X>()?` (todo `Option` para no filtrar nada con 422 del framework). Para JSON crudo exacto (sin TrimStrings/null) usa `request.content()` + `serde_json` (ver `me::preferences_update`).
4. Respuesta: `Json(json!({..})).into_response()`, o `support::message(422, "..")`, `support::validation("campo", "..")`, `NoContent.into_response()` (`laravel::http::NoContent`).
5. Registrar en `src/routes/web.rs`:
   - Pública: dentro de `route.prefix("/api").group(..)` sin middleware.
   - "self" (perfil, 2FA, logout, me; se puede usar durante el enrolamiento 2FA obligatorio): `route.middleware(authenticated()).group(..)`.
   - Protegida (exige 2FA de super_admin): `route.middleware(protected()).group(..)`; con permiso por menú: `.middleware(menu_access(("settings.security", "administrator")))` en la ruta.
   `authenticated()` = `ensure_authenticated` + `ensure_user_is_active` + `ensure_session_is_current` (`src/http/middleware/mod.rs`). `protected()` añade `ensure_two_factor_satisfied`.
6. **Clasificarla** en `tests/route_access_coverage.rs`: `PUBLIC` (método, uri), `SELF` o `PROTECTED` (con `true` si lleva `menu_access`). La lista es explícita, sin prefijos; una ruta nueva sin clasificar, o clasificada sin existir, hace fallar la prueba. Los parámetros de ruta se escriben como en `route:list` (`/api/me/sessions/{id}`).
7. Si usa un menú nuevo: crearlo en `auth/seed.rs::reference_data` (idempotente) y concederlo con `seed::grant`.
8. Pruebas HTTP del handler + una de permisos (sin sesión 401, sin menú 403, nivel bajo 403) como `tests/access.rs`.

## 2. Datos tipados (sin `#[model]`)
`#[derive(Clone, db::FromRow)] struct X {..}` y `db::query!("SELECT .. WHERE id = {id}").select_one_as().await?` (`auth/users.rs`). Captura solo nombres/campos (`{id}`, `{user.id}`); calcula antes cualquier otra expresión. `{...lista}` expande `IN`. Tipos: `laravel::time::Timestamp` (jiff; `.as_second()`), `PasswordHash` (nunca `Serialize`), `Option<T>` para NULL. `inet` y `jsonb`: bindea texto con `{ip}::inet` / `{json}::jsonb` y lee con `::text`. `insert_returning_id()`, `.update()`/`.delete()` devuelven filas afectadas, `.scalar::<T>()` una columna. Hora: usa `laravel::now()` (las pruebas la mueven con `app.travel(..)`), no `now()` de SQL, salvo defaults.

## 3. Migración (forward-only)
Archivo `database/migrations/AAAA_MM_DD_NNNNNN_nombre.rs` (ordena por nombre; el prefijo `0001_01_01_` es de las tablas del framework):
```rust
use laravel::db::AnyTransaction;
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> { tx.query("CREATE TABLE ..").statement().await?; Ok(()) }
```
Se ejecuta en transacción. Nunca editar una migración ya aplicada fuera de tu BD local (`migrate:fresh`): crea otra. SQL crudo cuando el schema builder no llega: FK compuesta, `UNIQUE (lower(email))`, triggers, `CHECK`, `inet`/`jsonb`. Ejemplos: `..._000002_create_users_tables.rs`, `..._000006_create_challenges_preferences_and_user_guard.rs` (trigger). Cambios de código con tabla nueva: `make api-rebuild` (aplica migraciones). El schema `core` lo crea `infra/postgres/init`; la migración de `core.demo_events` lo asegura con `IF NOT EXISTS`.

## 4. Job en cola (Valkey)
`src/jobs/send_password_reset.rs` (con reintentos: `#[job(tries = 3, backoff = 30.seconds())]`) y `demo_ping.rs` (publica en Valkey con `redis::default_connection()?.publish(..)`). Declarar en `jobs/mod.rs`. Despachar: `Job { .. }.dispatch().await?` (dentro de transacción espera al commit). NO metas secretos en el payload: genéralos dentro del job. En pruebas la cola es `sync`; usa `queue::fake()` + `assert_pushed_*` o `app.job(Job{..}).await.assert_succeeded()`.

## 5. Comando de consola
`#[command("open-sicaad:nombre")] pub async fn f(#[arg(long)] x: String, console: &mut Console) -> laravel::Result<()>` (`src/console/create_admin.rs`). Declarar en `console/mod.rs`. Salida: `console.success/info/error`, `console.line` (stdout). Tareas periódicas: `#[schedule::tasks] fn schedule(s: &mut Schedule) { s.call(f).hourly(); }` (`console/mod.rs`, `auth/maintenance.rs::prune`). Ejecutar: `make artisan ARGS="open-sicaad:nombre"`.

## 6. Prueba HTTP
```rust
mod common;
use common::*;
use laravel::testing::prelude::*;
#[laravel::test]
async fn algo(app: Application) -> laravel::Result<()> {
    user("a@example.org", "reader").await?;           // tests/common: crea usuario confirmable en la transacción de la prueba
    let session = signed_in(&app, "a@example.org").await;
    app.get("/api/me").with_cookies_from(&session).await.assert_ok().assert_json(json!({..}));
    Ok(())
}
```
- Cada petición empieza con jar vacío: encadena `.with_cookies_from(&respuesta_anterior)` (acumula).
- Entorno de pruebas en `src/testing.rs` (`SESSION_DRIVER=database`, `CACHE_STORE=memory`, `QUEUE_CONNECTION=sync`, bcrypt barato, `seed_once` de datos de referencia). Variante de entorno: `#[laravel::test(app = mi_app)]` con `app::testing::configure().with_env(..).create()` (ejemplos en `tests/throttle.rs`).
- IP: `.with_ip([a,b,c,d])`. Tiempo: `app.travel(31.seconds())`. Correo: `mail::fake()`. HTTP saliente: `client::fake().with("host/*", json!(..))`.
- Corre con `make test-api` (= `DATABASE_URL=$TEST_DATABASE_URL cargo test`). Cada test usa una copia aislada de la BD y su transacción se revierte.
- Los contadores de verificación de hash (`password::recorded_checks(email)`) son globales: usa correos únicos por prueba si los usas.

## 7. Prueba de concurrencia REAL
Patrón: `tests/concurrency.rs`. Las pruebas normales corren en una transacción de UNA conexión, así que `tokio::join!` ahí serializa y no prueba nada. En su lugar:
- App sin `refresh_database` apuntando a una BD aparte (`open_sicaad_conc`, derivada de `TEST_DATABASE_URL`) y `app.command("migrate:fresh --force")` al empezar; datos confirmados de verdad.
- UNA función `#[laravel::test(app = conc_app)]` que ejecuta los escenarios en orden (la BD es compartida; no en paralelo entre tests).
- Por escenario, varias rondas (`ROUNDS`) con usuarios distintos y `tokio::join!(req_a, req_b)`; para N peticiones `futures::future::join_all(reqs.map(|r| async move { r.await }))` (dev-dependency `futures`).
- Aserta el invariante (exactamente un 200; estado final coherente), no el orden.
- Usa IP distinta por petición si el escenario toca límites por IP (`ip()` helper).
- **Verifica que la prueba falla sin la protección** (quita `FOR UPDATE`, la condición del `UPDATE`, etc.) una vez y anótalo en el PR/spec.

## 8. Transacción con `FOR UPDATE`
```rust
let outcome = db::transaction(async |_| -> laravel::Result<Outcome<..>> {
    let Some(locked) = users::lock_current(&user, true).await? else { return Ok(Outcome::Stale) };
    // consumir código / cambiar datos / bump auth_version / borrar sesiones ..., todo aquí
    Ok(Outcome::Done(..))
}).await?;
```
`users::lock(id)` hace `SELECT .. FOR UPDATE OF u`; `lock_current(snapshot, same_password)` además revalida activo, `auth_version` y hash. Dentro de la transacción las funciones auxiliares pueden usar `db::query!` normal (se unen solas). Devuelve resultados con un enum y construye la `Response` DESPUÉS del commit; trabajo caro (bcrypt) antes de la transacción. Si algo debe sobrevivir a un rollback, usa `db::default_connection()?.outside_transaction()`. Modelo completo: `http/handlers/two_factor.rs`, `me::update_password`, `auth::reset_password`.

## 9. Correo
`#[derive(Mailable, Serialize)] #[mail(subject = "..", view = "mail.x", text = "mail.x-text")]` (`src/mail/reset_password.rs`) con vistas `resources/views/mail/*.html` (minijinja; en la vista de texto usa `{{ url|safe }}`). Enviar: `mail::to((email, nombre)).send(..)` dentro de un job. Transporte: Mailpit por HTTP (`mail/mailpit.rs`), mailer `mailpit` registrado en `app.rs`.

## 10. Auditoría
`audit::record(AuthEventKind::X, user_id, Some(&email), &Ctx::of(&request), json!({..})).await`. Evento nuevo: variante en `AuthEventKind` + `ALL` + `as_str` + `allowed_meta` (lista blanca) y prueba en `tests/audit.rs`.
