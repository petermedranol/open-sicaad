# 01 — Spec: laboratorio local (Rust + Laravel + PostgreSQL + Valkey)

Objetivo: un `docker compose up -d` levanta un laboratorio que demuestra que las piezas de la nueva versión open source de SICAAD interoperan. Es un esqueleto, no un port de sicaad_actualizacion.

## Reglas
- Todo corre en Docker: nunca `php`, `composer`, `cargo` ni `psql` directo en el host. El scaffolding (p. ej. `composer create-project`) se hace con `docker run --rm -u $(id -u):$(id -g) -v ...`.
- Código, archivos y variables en inglés. Comentarios y docs en español.
- Imágenes con versión fija (nunca `latest`).
- Sin secretos en `docker-compose.yml`: todo va por `.env` (gitignored) con `.env.example` versionado.
- Puertos del host que NO se pueden usar (otros proyectos): 3306, 3318, 8001, 8080, 8081, 8095, 8096. Verificar con `ss -ltn` antes de elegir. Propuesta: 8100 (Caddy), 5433 (Postgres), 6380 (Valkey), 8125 (Mailpit UI), 9100/9101 (MinIO). Publicar Postgres/Valkey solo en `127.0.0.1`.
- `git init` en la raíz con `.gitignore` adecuado (vendor, target, .env, node_modules, volúmenes). **No hacer commit.**

## Estructura
```
open-sicaad/
├── docker-compose.yml
├── .env.example
├── Makefile                 up, down, logs, ps, shell-api, shell-core, artisan, migrate, test, smoke, reset
├── infra/
│   ├── caddy/Caddyfile       :80 → /api/* y / a Laravel (php_fastcgi), /core/* a Rust (strip prefix)
│   ├── php/Dockerfile        php:8.4-fpm-bookworm (o la última 8.x estable con imagen oficial), multi-stage: target dev y prod
│   ├── postgres/init/        SQL de arranque: schemas acad, rh, fin, core + rol de app sin superusuario
│   └── rust/Dockerfile       multi-stage: dev (cargo-watch o cargo run) y prod (binario release en debian-slim o distroless)
├── apps/
│   ├── api/                  Laravel (última estable vía composer create-project laravel/laravel)
│   └── core/                 Rust (workspace cargo; crate binario `open-sicaad-core`)
└── docs/lab/
```

## Servicios
| Servicio | Imagen | Rol |
|---|---|---|
| caddy | caddy:2.x-alpine | reverse proxy único; en el VPS dará TLS automático |
| api | infra/php (dev) | Laravel con php-fpm, extensiones pdo_pgsql, redis (phpredis), intl, bcmath, gd/webp, zip, opcache, pcntl |
| worker | misma imagen | `php artisan queue:work redis` |
| scheduler | misma imagen | `php artisan schedule:work` |
| core | infra/rust (dev) | servicio Rust (axum + tokio + sqlx postgres + redis/fred) |
| postgres | postgres:18 (o 17 si 18 no está disponible) | healthcheck `pg_isready` |
| valkey | valkey/valkey:8.x-alpine | cache, sesión, colas, pub/sub (BSD, compatible con Redis) |
| mailpit | axllent/mailpit (versión fija) | SMTP de prueba |
| minio | minio/minio (tag RELEASE fijo) | almacenamiento S3 para archivos privados (disco `s3` de Laravel) |

Healthchecks en postgres, valkey y core; `depends_on` con `condition: service_healthy`. Límites de memoria razonables (el host es WSL2).

## Laravel (apps/api)
- `.env`: `DB_CONNECTION=pgsql`, `CACHE_STORE=redis`, `SESSION_DRIVER=redis`, `QUEUE_CONNECTION=redis`, `REDIS_CLIENT=phpredis`, `MAIL_HOST=mailpit`, `FILESYSTEM_DISK=s3` apuntando a MinIO (bucket creado al arrancar; usar `league/flysystem-aws-s3-v3`).
- Instalar API (`php artisan install:api`) para tener `routes/api.php`.
- `GET /api/health` → JSON `{ app, postgres, redis, core }` con ok/error de cada uno; `core` llama a `http://core:8080/health` con el cliente HTTP de Laravel.
- `POST /api/demo/jobs` → encola un job (`DemoPing`) que escribe una fila en `core.demo_events` y publica en el canal Valkey `open-sicaad.events`.
- Migración de `demo_events` en schema `core` (Postgres search_path o nombre calificado).
- Prueba Feature para `/api/health` (con pgsql real del compose) y prueba del job.

## Rust (apps/core)
- axum, tokio, sqlx (postgres, runtime tokio, rustls; sin macros `query!` que exijan BD en compilación), redis o fred, serde, tracing + tracing-subscriber JSON, config por env vars.
- `GET /health` → `{ status, postgres, redis }`.
- `GET /events/latest` → últimos 10 `core.demo_events`.
- Tarea en background que se suscribe a `open-sicaad.events` en Valkey y registra con tracing cada mensaje (demuestra Laravel → Rust).
- Al menos una prueba unitaria; `cargo clippy -- -D warnings` y `cargo fmt --check` limpios.
- Cache de `target/` y registry de cargo en volúmenes nombrados para que el rebuild en dev sea rápido.

## Smoke test (`make smoke`)
1. `curl localhost:8100/api/health` → todo ok.
2. `curl localhost:8100/core/health` → ok.
3. `curl -X POST localhost:8100/api/demo/jobs` → en ≤10 s aparece en `curl localhost:8100/core/events/latest` y en los logs de core se ve el mensaje pub/sub.

## Entrega
- README.md en la raíz: requisitos, `cp .env.example .env`, `make up`, URLs y puertos, cómo correr pruebas.
- Agregar `## Resultado` a este archivo: archivos creados, versiones reales usadas, comandos ejecutados con resultado, desviaciones y qué no se pudo verificar.

## Resultado

**Archivos creados:** `docker-compose.yml`, `.env.example`, `.gitignore`, `Makefile`, `README.md`, `scripts/smoke.sh`, `infra/{caddy/Caddyfile, php/Dockerfile, rust/Dockerfile, postgres/init/01-init.sh}`, `apps/core` (crate `open-sicaad-core`: `src/lib.rs`, `src/main.rs`), `apps/api` (Laravel: `HealthController`, `DemoController`, `Jobs/DemoPing`, migración `core.demo_events`, `tests/Feature/{HealthTest,DemoPingTest}.php`, `tests/TestCase.php`). `git init` hecho, sin commit.

**Versiones reales:** Laravel 13.45.0 (composer pidió ^13.17), PHP 8.4.28-fpm-bookworm, PHPUnit 12.5.47, PostgreSQL 18.7, Valkey 8.1.12-alpine, Caddy 2.11.9-alpine, Mailpit v1.34.1, MinIO RELEASE.2026-08-04T00-00-00Z (imagen `pgsty/minio`), Rust 1.100.1 (edition 2024), axum 0.8.9, sqlx 0.9.1, redis-rs 1.8.3, Composer 2.11.3, php-extension-installer 2.13.4.

**Comandos y resultado:**
- `make up` (up --build + wait de servicios de larga vida + migrate): todos healthy; `minio-init` terminó con exit 0 (bucket `open-sicaad`).
- `make smoke`: SMOKE OK (health 4/4 ok; `/core/health` ok; evento visible en `/core/events/latest` en ~2 s; mensaje pub/sub presente en logs de core).
- `make test`: PHPUnit 3 passed (9 assertions); cargo test 3 passed; clippy `-D warnings` limpio; `cargo fmt --check` limpio.
- Comprobado a mano: disco `s3` de Laravel escribe/lee en MinIO; correo llega a Mailpit; targets `prod` de PHP y Rust construyen.

**Desviaciones:**
- `minio/minio` y `minio/mc` ya no existen en Docker Hub ni Quay; se usa `pgsty/minio` (binario upstream, incluye `mc`) con tag RELEASE fijo.
- Valkey 8.1 (no 8.0) por ser la serie 8.x estable más reciente.
- Todos los puertos se publican solo en 127.0.0.1 (la spec lo exigía solo para Postgres/Valkey).
- Pub/sub: phpredis antepone el prefijo `open-sicaad-database-` al canal, así que `DemoPing` publica por una conexión `pubsub` sin prefijo (`config/database.php`).
- `DB_SEARCH_PATH=public,core` para que `migrate:fresh` (RefreshDatabase) también limpie el schema `core`.
- Las variables del contenedor (`DB_DATABASE=open_sicaad`) ganan sobre `phpunit.xml`; las pruebas fuerzan `open_sicaad_test` en `tests/TestCase.php`. Una primera ejecución sin esa protección vació la base de desarrollo (se remigró).
- `core` en dev usa `cargo run` (sin cargo-watch: no recarga solo; `docker compose restart core`).
- Caddy monta `apps/api` en solo lectura para servir `public/`; en prod habría que copiar los estáticos.
- Fuera del repo, en este host el credential helper `desktop.exe` falló al hacer pull; se usó `DOCKER_CONFIG` con config vacía solo en la sesión.

**Sin verificar:** despliegue prod/VPS con TLS; el stack completo con targets `prod`; rendimiento; recarga en caliente de Rust; consola web de MinIO y UI de Mailpit en navegador; `make up` desde cero tras `make reset` (`make up` se probó solo sobre un stack ya existente: idempotente, rc=0).

### Revisión 2

Cambios aplicados tras la revisión cruzada:
1. `tests/TestCase.php`: pone `pgsql.url=null`, fuerza la base `env('APP_DB_TEST','open_sicaad_test')` (misma variable que `infra/postgres/init`; ya no está en `phpunit.xml`) y valida la conexión efectiva con `select current_database()` (termina en `_test`; es más estricto que `getDatabaseName()`, que solo devuelve la config).
2. `.dockerignore` en la raíz (contexto de build de PHP y Rust): `.env*` salvo `.example`, `vendor`, `node_modules`, logs de storage, `*.sqlite`, `target`, `.git`.
3. `infra/php/Dockerfile`: etapas `runtime` (instalador de extensiones montado solo durante el RUN), `tools`, `dev`, `vendor-build` (`composer install --no-dev --optimize-autoloader`) y `prod`. Verificado: prod sin git, composer ni instalador; el pool tiene `user = www-data`.
4. `make init` genera con `openssl rand -hex 24` las contraseñas de Postgres, app DB, Valkey y MinIO (root y servicio); `.env.example` usa `change-me`.
5. Copia limpia: `dev-entrypoint.sh` crea `.env` e instala `vendor` si faltan; servicio one-shot `migrate`; worker, scheduler y core dependen de él con `service_completed_successfully` (se quitó la dependencia api→core para evitar un ciclo).
6. Healthchecks: postgres `pg_isready -h 127.0.0.1 -U <app> -d <db>`; valkey `valkey-cli -a $VALKEY_PASSWORD --no-auth-warning ping | grep -q PONG`.
7. `infra/minio/init.sh`: bucket + usuario `open_sicaad_laravel` con política limitada al bucket. Laravel usa esas credenciales (comprobado: put/get en s3 con `open_sicaad_laravel`). api y worker dependen de `minio-init` completado. Es idempotente (se reejecutó sin error).
8. Rust: host, puerto, usuario, password y db por separado; `PgConnectOptions` y `redis::ConnectionInfo` (sin URL con contraseña).
9. Rust: `acquire_timeout` de 2 s en el pool y `tokio::time::timeout` de 2 s en `/health` y `/events/latest`; al vencer, 503 con JSON. Prueba unitaria del timeout.
10. `scripts/smoke.sh`: valida UUID, busca el `ref` exacto (jq si existe; si no, grep del par `"ref":"<uuid>"`) y usa `curl --max-time 5`.
11. Rust fijado a `rust:1.100.1-bookworm`.
12. Nombres: `name: open-sicaad`, `container_name` `open-sicaad-{proxy,api,worker,scheduler,migrate,core,postgres,valkey,mailpit,minio,minio-init}`, red `open-sicaad-net`, volúmenes `open-sicaad-{pgdata,valkey,minio,caddy-data,caddy-config,cargo-target,cargo-registry,cargo-git}`, labels `org.opensicaad.project=open-sicaad` y `org.opensicaad.role=app|data|infra`. Los nombres de servicio no cambiaron. `make reset` borra proyecto, red y volúmenes.

Verificación desde cero (`make reset`, sin `.env` ni `apps/api/vendor`): `make up` rc=0 en 1 min 19 s; `make smoke` SMOKE OK (evento visible en 1 s); PHPUnit 3 passed (9 assertions); cargo test 6 passed; clippy y `cargo fmt --check` limpios.
No verificado: la ruta fallida de los timeouts con Postgres caído (solo hay prueba unitaria del helper).

### Revisión 3 (renombrado a Open SICAAD)

- Slug `open-sicaad`, nombre visible `Open SICAAD`. Compose: `name: open-sicaad`, contenedores `open-sicaad-<rol>`, red `open-sicaad-net`, volúmenes `open-sicaad-*`, labels `org.opensicaad.project` y `org.opensicaad.role`, imágenes `open-sicaad/api:dev` (api, worker, scheduler y migrate) y `open-sicaad/core:dev`. `make build-prod` construye `open-sicaad/api:prod` y `open-sicaad/core:prod` (en CI se publicarán como `ghcr.io/<owner>/open-sicaad-api|core`).
- Datos: base `open_sicaad`, usuario `open_sicaad_app`, pruebas `open_sicaad_test`, bucket `open-sicaad`, usuarios MinIO `open_sicaad_minio` y `open_sicaad_laravel`, política `open-sicaad-app-rw`. Postgres init y `TestCase` leen `APP_DB_TEST` (misma fuente).
- Rust: crate y binario `open-sicaad-core`, canal Valkey `open-sicaad.events`, campo `service=open-sicaad-core` en los logs. Laravel: `APP_NAME="Open SICAAD"` (el prefijo de cache queda `open-sicaad-database-`).
- Terraform: `name = "open-sicaad"`, label `project = "open-sicaad"`, comentarios DNS, bucket de backend de ejemplo `open-sicaad-tfstate` y ruta `/opt/open-sicaad` (cloud-init y README).
- El stack anterior (contenedores, red, volúmenes e imágenes) se eliminó antes de levantar el nuevo. No se movió el directorio raíz (queda pendiente).
- Verificación: `make reset && make up && make smoke && make test` en verde (PHPUnit 3 passed; cargo test 6 passed; clippy y fmt limpios; `cargo fmt` corregido tras el renombrado), `make build-prod` ok, `tf-fmt`, `tf-validate` y `tf-lint` rc=0. El `grep` de nombres anteriores sobre el repo sale vacío.
