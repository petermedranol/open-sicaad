# Verificación

Todo en Docker desde la raíz del checkout de `open-sicaad`. El servicio `web` (`ng build --watch`) comparte caché con `make web-*`: si un build falla con un error de `lmdb`/`refCount`, detén `web` (`docker compose stop web`), compila y vuélvelo a levantar (`docker compose start web`).

1. `make web-lint` (angular-eslint, incluye accesibilidad de plantillas): limpio.
2. `make web-test` (Vitest): todo en verde; añade pruebas de lo nuevo.
3. `make web-build` (producción, API real, sin mock): sin errores; vigilar presupuestos.
4. **E2E contra la API real**: `make e2e-real` (siembra `ana@`, `twofa@` con recovery `AAAA-BBBB-CCCC`, `super@`, token `valid-token` y los `e2e.*@example.org` de `scripts/seed-e2e-extra.sql`). Debe dar todo en verde y repetirse igual dos veces. `make e2e` corre el mismo suite con el mock del contrato (`ng build --configuration mock`). Capturas en `apps/web/e2e/screenshots/` (claro y oscuro para pantallas nuevas). Pruebas que mutan estado usan su propio usuario (`e2e/users.ts`); TOTP real con `totp(secret)`, esperando al siguiente paso de 30 s si necesitas dos códigos.
5. **Revisión visual rápida** con la skill `agent-browser` (el servicio `web` ya sirve en `http://localhost:8100`):
   ```
   agent-browser open http://localhost:8100/login && agent-browser snapshot -i
   ```
   Revisa en claro y oscuro (alterna con el menú de usuario → Tema), colapsado y expandido, ancho móvil y de escritorio; verifica foco con teclado y que no haya scroll horizontal.
6. (Opcional) auditoría con `web-design-guidelines` aplicando `design-guidelines-overrides.md`.
7. Reportar: archivos tocados, comandos y resultado (números de pruebas), capturas, desviaciones. No hacer commit sin autorización.

Credenciales de laboratorio y datos demo: ver `apps/api/src/console/seed_demo.rs` y `seed_e2e.rs` (solo lectura); nunca datos reales.
