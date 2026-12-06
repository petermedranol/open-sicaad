# Usuarios, accesos y perfiles — análisis y decisiones

Segundo módulo de Open SICAAD y **primer CRUD**: de aquí se extraerá la skill `open-sicaad-crud` (plantilla + generador). Diseño tomado de v5 (`../sicaad_actualizacion`: `features/settings/pages/users`, `.../accesses`, `Settings/UserController`, `Settings/AccessController`), sin su código.

## Hallazgos en v5 (lo que se corrige)
| v5 | Open SICAAD |
|---|---|
| Cualquiera con acceso a `settings/users` crea, edita o borra a **cualquier** usuario (sin plantel ni nivel) | Permisos por nivel en el menú + alcance por plantel/institución + "nadie asigna ni toca más de lo que tiene" |
| Borrado físico; accesos huérfanos (sin FK) | Desactivar como acción principal; soft delete solo super_admin; FKs |
| Sin activar/desactivar (`is_active` existe pero no se usa) | Desactivar/reactivar (cierra sesiones vía trigger existente) |
| El admin escribe la contraseña del usuario | Invitación por correo (72 h); el admin nunca conoce contraseñas |
| "Aplicar perfil" solo cambia la pantalla; endpoint sin usar | Aplicar en servidor, transacción, vista previa, reemplazar/agregar |
| Sin auditoría en usuarios ni accesos | `audit_logs` genérico + panel "Historial" |
| `CheckModuleAccess` no valida nivel | `menu.access:<menu>,<nivel>` por ruta |
| Formulario inline, confirmaciones con SweetAlert, tabla sin estado persistido | Modal de formulario, `confirm-dialog`, estado persistido |
| Controladores duplicados, rutas a métodos inexistentes, código muerto | Una sola implementación; prueba de cobertura de rutas |
| Sin CRUD de menús | Igual: los menús los declara cada módulo por migración (decisión D1) |

## Decisiones (grill-me, 2026-12-05)
| # | Decisión | Estado |
|---|---|---|
| D1 | Alcance: usuarios + accesos por menú + perfiles. **Sin CRUD de menús**: cada módulo registra sus menús en migraciones | Confirmada |
| D2 | **Sin roles globales.** Todo acceso es nivel por menú, como v5: `reader` < `operator` < `administrator` < `super_admin` < `platform_admin` | Confirmada |
| D3 | Desactivar/reactivar como acción principal; soft delete solo `super_admin`; nunca borrado físico | Confirmada |
| D4 | Contraseñas: invitación por correo (72 h); el admin reenvía invitación, manda enlace de restablecimiento o cierra sesiones; nunca escribe la contraseña | Confirmada |
| D5 | Alta/edición en **modal**; formularios grandes (accesos) en página propia | Confirmada |
| D6 | Campos: nombre, correo, institución/plantel, activo. Foto e identificador externo en fases posteriores | Confirmada |
| D7 | DataTable de la plantilla: paginación/búsqueda/orden en servidor, filtros, 5 filas (5/10/25/50), resaltado, menú ⋮, tarjetas móviles, **estado persistido**. Sin exportar ni ocultar columnas por ahora | Confirmada |
| D8 | Auditoría genérica `audit_logs` (lista blanca de campos) + panel "Historial" por registro | Confirmada |
| D9 | Sin importación desde v5 | Confirmada |
| D10 | Dos menús: `settings.users` (Usuarios) y `settings.accesses` (Accesos y perfiles) | Confirmada |
| D11 | Usuarios por nivel: `reader` ver · `operator` crear/editar nombre · `administrator` + correo/plantel, desactivar/reactivar, invitación, restablecimiento, cerrar sesiones · `super_admin` todo en todos los planteles de su institución + eliminar/restaurar · `platform_admin` en todas las instituciones | Confirmada |
| D12 | **Nadie reparte más de lo que tiene**: solo asigna menús que tiene, con nivel ≤ al suyo; no modifica a quien tenga nivel mayor que el suyo en `settings.users` o `settings.accesses` | Confirmada |
| D13 | Aplicar perfil: "Reemplazar" o "Agregar sin quitar", con vista previa; en servidor, transacción, auditado; respeta D12 | Confirmada |
| D14 | Perfiles por institución; los crea/edita `super_admin` de `settings.accesses`; los demás solo aplican | Confirmada |
| D15 | 2FA obligatorio: `platform_admin` siempre; `super_admin` en cualquier menú; `administrator`+ en `settings.users`/`settings.accesses` (configurable por `.env`, salvo platform_admin) | Confirmada |
| D16 | Nivel `platform_admin` ("Administrador de plataforma", prioridad 5): opera todas las instituciones con selector; solo lo asigna otro platform_admin; el primero solo por comando | Confirmada |
| D17 | Menú `platform.institutions` (instituciones y planteles) solo para `platform_admin`. Por comando solo el arranque (primera institución y primer platform_admin) | Confirmada |
| D18 | Alcance: `platform_admin` → todas las instituciones; `super_admin` → todos los planteles de su institución; demás → solo su plantel. Fuera de alcance = 404 | Propuesta (regla de v5 + D16) |
| D19 | Menús "self" (`menus.is_self`): visibles para todo usuario autenticado sin fila de acceso (p. ej. Seguridad); sus rutas son `/api/me/*` | Propuesta |
| D20 | Contrato estándar de listas para todo CRUD (ver spec 01 §Contrato de listas) | Propuesta |

## Fases
| Fase | Spec | Contenido |
|---|---|---|
| 1 (paralelo) | `01-spec-access-model.md` (backend) · `02-spec-shared-ui.md` (front) | Niveles por menú y alcance; quitar `user_roles`; 2FA por nivel; auditoría genérica; contrato de listas — y en el front: DataTable, select con búsqueda, page-header, modal de formulario, panel de historial |
| 2 | `03-spec-users.md` | CRUD de usuarios + invitaciones (referencia para la skill `open-sicaad-crud`) |
| 3 | `04-spec-accesses.md` | Asignación de accesos y perfiles |
| 4 | `05-spec-institutions.md` | Instituciones y planteles (platform_admin) |

Después de la fase 2: extraer la skill `open-sicaad-crud` y probarla generando Planteles (fase 4).
