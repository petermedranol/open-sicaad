---
name: open-sicaad-module
description: Flujo completo para crear o migrar un módulo de Open SICAAD (análisis con decisiones, spec, implementación, revisión cruzada, pruebas, entrega). Usar al arrancar cualquier módulo o funcionalidad no trivial en apps/api + apps/web; no para cambios de una línea.
---

# Módulo nuevo en Open SICAAD

Open SICAAD se construye desde cero: del sistema v5 (`../sicaad_actualizacion`, `../sicaad_legacy`) se toma el **diseño y las reglas de negocio**, nunca el código, el SQL ni los datos. Stack: API Laravel Rust (`apps/api`, skill `laravel-rust`), front Angular (`apps/web`, skill `open-sicaad-ui`), Postgres 18, Valkey, Caddy. Todo corre en Docker (`make …`).

## Roles
| Rol | Quién | Regla |
|---|---|---|
| Orquesta, decide, verifica | Opus (sesión principal) | escribe análisis y spec; clasifica hallazgos; corre la verificación final |
| Localiza | Explore (Haiku) | solo lectura; rutas, líneas, hallazgos |
| Implementa | implementer (Sonnet) | **único que escribe código** |
| Revisa | codex-reviewer (Codex, solo lectura) | specs de alto impacto y código no trivial |
| Imágenes | asset-designer (Codex) | solo en carpeta dedicada; Opus revisa antes de moverla |

## Flujo
1. **Decisiones primero (`grill-me`).** Antes de escribir nada, correr la skill `grilling` con el usuario sobre el módulo: alcance, actores y niveles de acceso, reglas de negocio, datos que persisten, estado de UI que se guarda, convivencia con v5. Los hechos se investigan con subagentes (en v5: Explore sobre `../sicaad_actualizacion` o `../sicaad_legacy74`); las decisiones las toma el usuario.
2. **Análisis**: `docs/<module>/README.md` con hallazgos de v5 (lo que se corrige), tabla de decisiones `Dn` con estado (confirmada / propuesta), fases.
3. **Spec numerada**: `docs/<module>/NN-spec-<tema>.md` con la plantilla de abajo. Si toca auth, permisos, datos o infraestructura → codex-reviewer revisa la spec antes de implementar.
4. **Implementación**: encargo corto al implementer (objetivo, spec, contexto mínimo, restricciones extra, pruebas, entrega ≤ 25 líneas). Backend y front en paralelo contra el contrato HTTP fijado en la spec; el front usa mock solo en su configuración `mock`.
5. **Revisión cruzada**: codex-reviewer sobre el código; `web-design-guidelines` sobre las pantallas (con los overrides de `open-sicaad-ui`); `/security-review` si toca auth o permisos. Opus clasifica cada hallazgo: ACEPTADO / PLAUSIBLE / DESCARTADO (con motivo). Un solo encargo agrupado de correcciones; máximo una re-revisión de lo corregido.
6. **Verificación de Opus**: `make test-api`, `make web-test`, `make e2e-real` (contra la API real, repetible), `make smoke`, y un vistazo con `agent-browser` a las pantallas nuevas. Reportar números reales.
7. **Usuario prueba** en http://localhost:8100. Nada de commit hasta su visto bueno.

## Plantilla de spec
```
# NN — Spec: <tema>
Contexto y decisiones: README.md (Dn).
## Esquema            tablas, columnas, índices, FKs; particiones si aplica; nada de BLOB (archivos en S3 + tabla índice)
## Reglas             numeradas = criterios de aceptación, cada una con su prueba
## Acceso             menú(s) y nivel mínimo por ruta (menu.access); alcance por plantel; 404 entre planteles
## Contrato HTTP      tabla método + ruta → éxito / error, cuerpos exactos (el front se construye contra esto)
## UI                 pantallas, componentes, estado de UI que se persiste con PreferencesService (obligatorio)
## Pruebas            backend (incluida concurrencia real si hay carreras), front unitarias, e2e reales
## Entrega            "## Resultado": archivos, comandos → números, desviaciones, riesgos, no verificado
```

## Reglas que aplican a todo módulo
- Código, rutas, tablas y columnas en **inglés**; textos de UI y mensajes en **español**.
- Toda ruta de la API clasificada en `RouteAccessCoverageTest` (pública / self / protegida con `menu.access`); acceso que rechaza por defecto.
- Escrituras con riesgo de carrera → transacción con `FOR UPDATE` + prueba de concurrencia real que falla sin el bloqueo.
- Auditoría con lista blanca de campos; nunca secretos, tokens ni datos sensibles en logs.
- **Estado de UI siempre persistido** (localStorage inmediato + `/api/me/preferences`) con prueba "cambiar → refresh → se conserva".
- Datos de ejemplo siempre sintéticos (`@example.org`); nunca datos reales de alumnos ni empleados.
- Documentación actualizada de librerías: usar Context7 (MCP) antes que adivinar APIs de Angular 22, Tailwind 4, daisyUI 5 o Laravel Rust.
