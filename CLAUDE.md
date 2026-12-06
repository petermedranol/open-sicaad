# Open SICAAD: guía para Claude y colaboradores con agentes

Sistema escolar open source de control académico y administrativo. Proyecto nuevo: del sistema v5 de CECyTE (`../sicaad_actualizacion`) se toma el diseño, no el código ni los datos.

## Idioma
- Responde al usuario en **español**.
- Código, archivos, rutas, tablas y variables en **inglés**; textos de UI y mensajes en español.

## Stack
| Pieza | Dónde | Skill |
|---|---|---|
| API Laravel Rust 0.2.0 (beta, versión fijada) | `apps/api` | `laravel-rust` |
| Front Angular 22 + Tailwind 4 + daisyUI 5 + CDK | `apps/web` | `open-sicaad-ui` |
| Servicio Rust axum (se fusionará con la API) | `apps/core` | — |
| Postgres 18, Valkey 8, MinIO, Mailpit, Caddy | `docker-compose.yml` | — |
| VPS con OpenTofu/Terraform (Hetzner) | `infra/terraform` | — |

## Reglas duras
- **Docker para todo:** `make up`, `make test-api`, `make web-test`, `make e2e-real`, `make smoke`, `make api-rebuild` (recompila api + worker + scheduler juntos). Nunca cargo, node ni psql directo en el host.
- **Sin commits** hasta que el usuario pruebe en http://localhost:8100 y lo autorice.
- **Sin secretos en git:** `.env` generado por `make init`; tokens de nube solo como variables de entorno; nunca hacer `apply` de Terraform sin autorización explícita.
- **Datos sintéticos** siempre (`@example.org`).
- **Estado de UI siempre persistido** en todos los módulos (ver `open-sicaad-ui`).

## Política de edición de código
- Herramientas nativas `Read`/`Edit`/`Write` primero; Python solo para transformaciones masivas o estructuradas.
- Inspecciona antes de modificar; agrupa cambios relacionados.
- Rust: `cargo fmt` y `cargo check` tras cambios relevantes, **dentro de Docker** (`make` o `docker compose exec`), nunca en el host.
- Valida por unidad de trabajo; la suite completa (`make test-api`, `make web-test`, `make e2e-real`) al cerrar cada unidad.
- Nunca sacrificar seguridad ni calidad por ahorrar tokens.

## Cómo se hace un módulo
Skill `open-sicaad-module`: decisiones con `grill-me` → análisis `docs/<module>/README.md` → spec numerada → implementer → revisión cruzada (Codex + `web-design-guidelines` + `/security-review` si es auth) → verificación → prueba del usuario.

## Herramientas
- `agent-browser`: verificación visual rápida (`agent-browser open http://localhost:8100 && agent-browser snapshot -i`).
- Context7 (MCP, `.mcp.json`): documentación actualizada de librerías.
- Procedencia de skills de terceros: `.claude/skills/SOURCES.md`.

## Documentación
- `docs/lab/`: análisis inicial, laboratorio y Terraform.
- `docs/auth/`: autenticación y acceso (decisiones D1–D17, specs 01–03).
- `docs/frontend/ui-design-rules.md`, `docs/brand/`.
