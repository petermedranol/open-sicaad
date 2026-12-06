# Open SICAAD dev lab

Laboratorio local (Docker) para la nueva versión open source de Open SICAAD: Rust (core) + Laravel Rust (API) + PostgreSQL + Valkey + Caddy + Mailpit + MinIO. Especificación: `docs/lab/01-spec-local-lab.md`.

## Requisitos
- Docker Engine con Compose v2 y `make`. No se necesita PHP, Composer, Rust ni psql en el host.
- Puertos libres en 127.0.0.1: 8100, 5433, 6380, 8125, 9100, 9101.

## Arranque
```bash
cp .env.example .env   # opcional: `make up` lo hace y genera APP_KEY, APP_UID y APP_GID
make up                # construye, levanta, espera healthchecks y migra
make smoke             # prueba de humo extremo a extremo
```

## URLs y puertos (solo 127.0.0.1)
| Servicio | URL / puerto |
|---|---|
| Caddy (API Laravel Rust en `/api/*` y `/sanctum/*`, Rust en `/core/*`) | http://localhost:8100 |
| PostgreSQL 18 (usuario `open_sicaad_app`, base `open_sicaad`) | localhost:5433 |
| Valkey | localhost:6380 |
| Mailpit UI | http://localhost:8125 |
| MinIO API / consola | http://localhost:9100 / http://localhost:9101 |

Credenciales de desarrollo: ver `.env.example`.

## Nombres
Proyecto `open-sicaad`; contenedores `open-sicaad-*` (el proxy es `open-sicaad-proxy`), red `open-sicaad-net`, volúmenes `open-sicaad-*`. Los servicios de compose (`api`, `core`, `postgres`...) conservan su nombre. `docker ps -a --filter label=com.sicaad.project=open-sicaad` lista todo el laboratorio.

## Pruebas
```bash
make test        # cargo test de la API (Laravel Rust, base open_sicaad_test_N) + cargo test + clippy -D warnings + fmt --check
make test-api    # solo la API
make test-core   # solo Rust
```

## Otros comandos
`make down`, `make logs`, `make ps`, `make shell-api`, `make shell-core`, `make artisan ARGS="route:list"`, `make migrate`, `make api-rebuild` (recompila y recrea api+worker+scheduler juntos tras cambiar código de la API), `make e2e-real`, `make reset` (borra volúmenes).

## Notas
- Imágenes con versión fija. `minio/minio` ya no se publica en Docker Hub/Quay: se usa `pgsty/minio` (ver spec, sección Resultado).
- Los targets `prod` de `infra/api` e `infra/rust` existen y compilan, pero el compose solo usa `dev`.
- Las pruebas de la API usan copias de `open_sicaad_test` (`TEST_DATABASE_URL`, rol con permiso para crear bases).
