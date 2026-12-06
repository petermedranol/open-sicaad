---
name: cambio
description: Flujo estándar para aplicar un cambio en Open SICAAD (revisar Git, elegir flujo corto o de módulo, validar en Docker preservando el código de salida, cerrar con lo que cambió y cómo probarlo). Solo se activa cuando el usuario escribe /cambio <tarea>.
disable-model-invocation: true
argument-hint: <qué quieres cambiar y cuándo lo das por bueno>
---

# /cambio

Tarea: $ARGUMENTS

Trabaja desde la raíz del checkout de `open-sicaad` y sigue el `CLAUDE.md` y las skills del repo.

## 0. Entender la tarea
- Si la tarea de arriba está vacía, pregunta qué se quiere cambiar y detente hasta tener respuesta.
- Si es clara, deduce y escribe al inicio (sin preguntar):
  - **Objetivo**: qué cambia y por qué.
  - **Listo cuando**: 1–3 resultados observables y verificables.
  - **Fuera de alcance**: lo que se conserva tal cual (si el usuario no lo dijo, lo que razonablemente no debe tocarse).
- Pregunta solo por decisiones que cambien el resultado.

## 1. Estado y contexto
- `git status --short` antes de editar; respeta el trabajo previo (no revertir ni pisar cambios ajenos).
- Lee los archivos relevantes antes de modificarlos.
- Elige el flujo:
  - **Corto**: cambio puntual sin reglas de negocio nuevas → editar (o delegar a implementer) y validar.
  - **Módulo**: módulo nuevo o decisiones de negocio → skill `open-sicaad-module` (grill-me, spec, revisión).

## 2. Delegación (si aplica)
- A implementer: rutas exactas, criterios de "Listo cuando", la regla del proyecto que aplique (skills `laravel-rust` / `open-sicaad-ui`, política de edición) y entrega breve.
- A codex-reviewer (solo lectura) cuando toque seguridad, permisos, datos, infraestructura o código no trivial. Si `git diff` está vacío porque los archivos siguen sin seguimiento, pásale las **rutas exactas** tocadas.

## 3. Validación en Docker
- Primero la prueba más cercana al cambio (una prueba, un archivo de pruebas, `cargo check`, `ng test` del componente).
- Al cerrar la unidad, la verificación del proyecto que corresponda: `make test-api`, `make web-lint && make web-test && make web-build`, `make e2e-real`, `make smoke`.
- **Preserva el código de salida**: en cualquier pipeline activa `set -o pipefail` y deja el pipeline como **última instrucción**, para que Bash devuelva su estado real (nada después que lo sobrescriba, ni siquiera un `echo`):
  ```bash
  set -o pipefail
  make test-api 2>&1 | tail -20
  ```
  Reporta el código real de cada comando, no solo el texto filtrado.

## 4. Cierre
- Si `git diff` no muestra los cambios porque los archivos siguen sin seguimiento, revisa directamente las rutas tocadas: relee lo modificado y compáralo con lo que viste al inicio.
- Reporta:
  - **Archivos tocados** (rutas).
  - **Comandos y resultados**, con su código de salida.
  - **Sin verificar**: lo que no se pudo comprobar y por qué.
  - **Cómo probarlo** en http://localhost:8100 (pasos concretos, usuario de lab si aplica).
- **No hagas commit**: espera la autorización explícita del usuario.
