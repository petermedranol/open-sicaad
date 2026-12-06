# Cheatsheet de la API de Laravel Rust 0.2.0 usada en este repo

Todo verificado compilando en `apps/api`. Docs completas: ver "Docs del framework" en `SKILL.md`.

| Necesito | API | Ejemplo en el repo |
|---|---|---|
| Registrar rutas | `Router::{get,post,put,delete}`, `.prefix("/api").group(|route| ..)`, `.middleware(x).group(..)`, `.fallback(..)`, `.without_middleware::<T>()` | `routes/web.rs` |
| Grupo de middleware | `MiddlewareGroup::new().with(a).with(b)` | `http/middleware/mod.rs` |
| Middleware propio | `#[middleware] pub async fn f(auth: Auth<AuthUser>, request: Request, next: Next [, param]) -> laravel::Result<Response>` ; `next.run(request).await` | idem |
| Usuario | `Auth<U>`: `.user()`, `.login(&u).await`, `.check()`; guard: `auth.session::<AuthUsers>()` en `app.rs`; `AuthUsers: UserProvider` | `auth/users.rs` |
| Sesión | `Session`: `get::<T>(k)`, `put(k,v)`, `forget(k)`, `id()`, `regenerate()`, `invalidate()`, `token()` | `auth/sessions.rs` |
| Petición | `request.ip()`, `.header("user-agent")`, `.parse::<T>()?`, `.content()`, `.cookie(n)` | `http/handlers/auth.rs` |
| Respuesta | `Json(v)`, `NoContent`, `.into_response()`, `.with_status(n)`, `.with_header(k,v)`, `.with_cookie(..)` | `http/support.rs` |
| Abortar | `.or_abort(404)?`, `laravel::abort(404)`, `laravel::abort_with(500, "msg")` | `handlers/admin.rs`, `auth/access.rs` |
| SQL | `db::query!(".. {x} ..").select()/select_one()/select_as::<T>()/select_one_as()/scalar::<T>()/insert()/insert_returning_id()/update()/delete()/statement()` ; filas: `row.try_get::<T>("col")` | `auth/*.rs` |
| Transacción | `db::transaction(async |tx| { .. })` ; `db::query!(tx, ..)` opcional | `handlers/auth.rs::reset_password` |
| Hash | `hash::make(&str)`, `hash::check(pw, hash)`, `hash::needs_rehash`, `hash::MAX_PASSWORD_BYTES` | `auth/password.rs` |
| Cifrado | `crypt::encrypt_string/decrypt_string` | `auth/twofactor.rs` |
| Aleatorio | `laravel::str::random(n)`, `laravel::str::uuid()` | `jobs/`, `auth/sessions.rs` |
| Hora | `laravel::now()` (`.timestamp().as_second()`), `Timestamp::from_second` | `auth/throttle.rs` |
| Rate limit | `rate_limit::attempt(key, Limit::per_minute(n))` → `Result<Result<Quota,TooManyAttempts>>`; `.retry_after().as_secs()` | `handlers/auth.rs::forgot_password` |
| Cola | `#[derive(Queueable)]` + `#[job(tries=..)] impl X { async fn handle(self) -> laravel::Result<()> }` ; `X{..}.dispatch().await` | `jobs/` |
| Eventos | `#[derive(Event)]`, `#[listener] async fn f(e: Event<T>)`, `T{..}.dispatch().await` | `auth/audit.rs` |
| Correo | `#[derive(Mailable)]`, `mail::to(..).send(..)`, `impl Transport` + `app.mail().extend(..)` + `config.mail.add_mailer(..)` | `mail/`, `app.rs` |
| HTTP saliente | `laravel::http::client::{get,post}(url).form(..).json(..).await` ; `.successful()`, `.json::<T>()` | `auth/captcha.rs` |
| Valkey | `redis::exists/get/set`, `redis::default_connection()?.publish(ch, msg)` | `handlers/system.rs`, `jobs/demo_ping.rs` |
| Config propia | `#[derive(Clone, Section)]` + `#[env("VAR", default = .., separator = ",")]`; leer `laravel::config().section::<T>()` | `config/auth_security.rs` |
| Config del framework | `laravel::config().{app,session,mail,hashing}` | `boot.rs` |
| Arranque | `.booted(async |_| ..)`, `.with_config`, `.with_services(|app| app.instance(..))`, `.with_middleware(|m,cfg| m.trust_proxies(..))` | `app.rs` |
| Consola | `#[command("n")]`, `Console::{info,success,error,line}` | `console/*.rs` |
| Pruebas | `#[laravel::test]`, `app.get/post/put/delete(..).json(..).with_cookies_from(&r).with_ip(..).header(..).acting_as(&u).with_session(..)`, `app.travel(..)`, `app.command("..")`, `app.job(J{..})`, `mail::fake()`, `queue::fake()`, `client::fake()`, `assert_ok/assert_status/assert_json/assert_exact_json/assert_json_path/assert_unauthorized/assert_forbidden/assert_not_found`, `response.session(k)`, `response.cookie(n)` | `tests/` |

Versión de crate de apoyo: `totp-rs` 5 (SHA1, 6 dígitos, 30 s, ventana ±1; features `otpauth`, `gen_secret`), `qrcode` 0.14 (SVG), `hmac`/`sha2`/`hex`/`subtle`/`sha1` (HMAC, hashes, comparación en tiempo constante, HIBP). Dev: `futures`.
