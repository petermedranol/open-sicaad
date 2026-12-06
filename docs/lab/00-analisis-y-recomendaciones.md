# 00 — Análisis de sicaad_actualizacion y recomendaciones para la versión open source

Fecha: 2026-12-05. Fuente: `../sicaad_actualizacion` (546 commits), medido con grep. Los conteos son líneas que coinciden con cada patrón, no ocurrencias revisadas una por una.

## 1. Qué hay hoy

| Área | Estado |
|---|---|
| Stack | Laravel 12 (PHP 8.2 local / 8.4 prod) + Angular 20 + daisyUI. MySQL 8 local, MariaDB 10.11 en prod (cPanel, sin root, sin composer) |
| Tamaño backend | 90 controllers, 175 services, 68 models, 172 migraciones, 39 comandos artisan, 12 jobs, 27 archivos de rutas por módulo |
| Frontend | 18 features (académico, financiero, correspondencia, firma, portal alumnos, validaciones públicas por QR…) |
| Tareas programadas | 23 en `routes/console.php`; varias cada 1–2 min (`attendance:fetch-punches`, `mail:process-outbox`, `*:refresh-stats --changed`) |
| Colas/cache/sesión | Todo en driver `database` (MySQL hace de cola, cache y sesión) |
| Tiempo real | Ably en prod; Reverb instalado |
| Pruebas | 53 archivos `*Test.php` |
| CI/CD | Ninguno (`.github/` solo trae instrucciones de Copilot). Deploy manual por `git subtree` |
| IaC | No hay Terraform, Ansible ni k8s |

### Lo que bloquea pasar a PostgreSQL

El código depende fuertemente del dialecto MySQL y de las consultas entre bases de datos:

| Patrón | Líneas | Equivalente en Postgres |
|---|---|---|
| SQL crudo (`DB::raw`, `selectRaw`, `whereRaw`, `DB::statement`…) | 801 | revisar una por una |
| Backticks | 1 895 | comillas dobles o sin comillas |
| Referencias a `sicaad2_*` (cross-DB) | 899 | **schemas** en una sola BD (`acad`, `rh`, `fin`) |
| `IFNULL` / `DATE_FORMAT` / `CONCAT_WS` / `GROUP_CONCAT` / `FIND_IN_SET` | 82 / 69 / 13 / 3 / 9 | `COALESCE` / `to_char` / `concat_ws` / `string_agg` / `= ANY(array)` |
| `ON DUPLICATE KEY` / `INSERT IGNORE` / `REPLACE INTO` | 54 / 6 / 1 | `ON CONFLICT … DO UPDATE / DO NOTHING` (o `upsert()` de Eloquent) |
| `CREATE TRIGGER` (sincronización legacy→v5) | 29 | no portar; ver §3 |
| `ENGINE=`, `ON UPDATE CURRENT_TIMESTAMP`, `sql_mode` | 92, 10, 1 | quitar; `updated_at` lo maneja Eloquent |

**Conclusión:** portar el código actual a Postgres cuesta casi lo mismo que reescribirlo. La versión open source debe ser un **proyecto nuevo** (este repo) que reutiliza el diseño (reglas de negocio, normalización, módulos, UI), no el SQL. Es una buena oportunidad: Postgres resuelve de forma nativa cosas que hoy se parchan (FKs sobre tablas particionadas, schemas en lugar de BDs cruzadas, `jsonb`, CTE recursivas para el árbol de menús/conceptos, RLS para el alcance por plantel).

### Riesgos que no hay que heredar

1. **Secretos en el historial.** `docker-compose.yml` lleva contraseñas literales y está versionado. No publiquen el repo actual tal cual: empiecen con historial limpio (este repo) y corran `gitleaks` antes de abrir cualquier cosa.
2. **Datos personales.** CURP, fotos, kardex y calificaciones están cubiertos por la LGPDPPSO. En el repo público y en el VPS de laboratorio solo debe haber **datos sintéticos** (seeders con Faker en `es_MX`).
3. **Acoplamiento a CECyTEC.** Plantel, prefijo `sicaad2_`, relay de correo de DG, rutas `/home2/sicaad2`. En el open source todo esto pasa a configuración y a un modelo multi-institución (`institution_id` + `campus_id`).
4. **Huecos de acceso ya detectados** (`CheckModuleAccess` solo valida que el menú exista). En la nueva versión el acceso se diseña desde el inicio: políticas de Laravel + RLS en Postgres como segunda barrera.

## 2. Arquitectura propuesta

```
              Caddy (TLS automático)
             /            \
   Laravel (php-fpm/Octane)   Rust core (axum)
   - auth, usuarios, CRUD     - API pública de validación (QR) de alto tráfico
   - reglas de negocio        - checadas (msgpack) y cálculos pesados (stats, incidencias)
   - Excel, PDF, correo       - ETL legacy MySQL → Postgres
             \            /    - miniaturas de imágenes
         PostgreSQL ── Valkey ── almacenamiento S3
```

**Qué va en Rust y qué no.** Rust conviene donde hay volumen, latencia o CPU: las tareas que hoy corren cada 1–2 min, la validación pública por QR (expuesta a internet, superficie mínima) y el ETL. El CRUD, la autenticación y las reglas de acceso se quedan en Laravel: ahí la productividad pesa más que el rendimiento, y partir eso en dos lenguajes duplica la lógica de permisos.

**Comunicación Laravel ↔ Rust.** El lab usa pub/sub de Valkey solo para la demo. En serio usen una de estas dos:
- **Tabla outbox en Postgres** + Rust que la consume (`FOR UPDATE SKIP LOCKED` o `LISTEN/NOTIFY`). No se pierde nada aunque Rust esté caído. Recomendada.
- **Valkey Streams** con consumer groups, si se quiere desacoplar de la BD.

Pub/sub pierde los mensajes si el suscriptor no está conectado.

**Contrato.** Definan el API de Rust con OpenAPI (`utoipa`) y generen el cliente; si comparten tablas, que Laravel sea dueño de las migraciones y Rust solo lea o escriba en su schema (`core`).

## 3. Datos legacy

Los 29 triggers MySQL actuales sirven para convivir con v2. Para el open source:
- **Carga inicial:** `pgloader` (MySQL → Postgres) a un schema `legacy_raw`, y de ahí transformaciones SQL/Rust al modelo normalizado.
- **Sincronización continua** (solo si una institución convive con v2): `mysql_fdw` para leer legacy desde Postgres sin copiar, o un ETL incremental en Rust por `id`/fecha. Debezium es lo más robusto pero pesado para un VPS.
- Mantengan la regla actual de medir el llenado histórico real antes de diseñar cada tabla.

## 4. Tecnologías adicionales recomendadas

| Necesidad | Recomendación | Por qué |
|---|---|---|
| Cache/colas | **Valkey** en lugar de Redis | Redis 8 es AGPL/SSPL/RSAL; Valkey es BSD y compatible. Mejor para un proyecto abierto |
| Colas Laravel | **Horizon** | panel y métricas de la cola en Valkey |
| Tiempo real | **Reverb** (autohospedado) | quita la dependencia de Ably |
| Rendimiento PHP | **Octane + FrankenPHP** (fase 2) | menos latencia; evaluar después de tener el lab estable |
| Archivos | S3 compatible: MinIO en el lab; en el VPS **Garage**, SeaweedFS o el object storage del proveedor | la edición comunitaria de MinIO quedó en modo mantenimiento y con menos funciones; no la usen para producción sin revisar su estado actual |
| Correo dev | **Mailpit** | ver los correos sin enviarlos |
| Búsqueda | Meilisearch (opcional) | si el buscador de alumnos/empleados se vuelve lento; antes, `pg_trgm` en Postgres |
| Observabilidad | OpenTelemetry → Grafana + Loki + Prometheus (o Uptime Kuma para empezar) | hoy no hay métricas ni alertas |
| Respaldos | **pgBackRest** o WAL-G a object storage + prueba de restauración mensual | hoy no hay respaldos automáticos descritos |
| Secretos | **SOPS + age** en el repo, o el gestor de secretos de CI | nada de contraseñas en `docker-compose.yml` |
| CI | GitHub Actions: lint (Pint, clippy, fmt), pruebas, build de imágenes a GHCR, escaneo con Trivy y gitleaks | hoy no hay CI |
| Calidad | Larastan nivel 6+, Pest; `cargo deny` para licencias y vulnerabilidades | |
| Licencia | **AGPL-3.0** si quieren que quien lo hospede publique sus cambios; MIT/Apache si buscan máxima adopción | decisión de la institución, debe tomarse antes de publicar |

## 5. Del lab al VPS con Terraform

**Principio:** el VPS no compila nada. CI construye las imágenes, las sube a GHCR y el VPS solo hace `docker compose pull && up -d` con un `docker-compose.prod.yml`.

```
infra/terraform/
├── versions.tf        providers fijados (proveedor del VPS + cloudflare para DNS)
├── backend.tf         estado remoto en bucket S3 compatible (nunca tfstate en git: guarda secretos)
├── main.tf            servidor, llave SSH, firewall, volumen para datos de Postgres, IP fija
├── dns.tf             registros A/AAAA
├── cloud-init.yaml    usuario deploy, Docker, ufw, fail2ban, unattended-upgrades, sin login root ni por contraseña
├── variables.tf / outputs.tf
└── envs/{lab,staging}.tfvars
```

1. **Proveedor.** Hetzner Cloud es el más económico para esto (4 vCPU / 8 GB alcanza para el stack completo con datos sintéticos) y tiene provider de Terraform maduro; DigitalOcean o Vultr son alternativas. Si el VPS debe estar en México por requisitos de datos, revisen eso primero.
2. **Firewall:** solo 80/443 públicos; 22 restringido a su IP o, mejor, sin SSH público usando Tailscale. Postgres y Valkey nunca expuestos.
3. **Datos de Postgres en un volumen aparte** del disco del servidor, para poder recrear el servidor sin perder la BD.
4. **Deploy:** GitHub Actions → SSH → `docker compose pull && up -d` y `php artisan migrate --force`. Alternativa con menos scripts: Kamal (sirve para cualquier imagen, no solo Rails).
5. **Estado y secretos:** backend remoto con bloqueo; variables sensibles como `TF_VAR_*` en CI, nunca en `.tfvars` versionados.

## 6. Ruta sugerida

| Fase | Entregable |
|---|---|
| 0 | Lab local funcionando (spec 01) |
| 1 | Modelo base en Postgres: instituciones, planteles, usuarios, roles, menús y acceso con RLS; seeders sintéticos |
| 2 | Primer módulo vertical completo (sugerencia: **validación pública por QR** en Rust + emisión en Laravel; es pequeño, público y prueba toda la cadena) |
| 3 | CI (lint, pruebas, imágenes, escaneos) |
| 4 | Terraform + VPS de laboratorio con TLS, respaldos y monitoreo |
| 5 | Siguientes módulos por orden de valor: checadas/incidencias (Rust), académico, financiero |

## Decisiones pendientes del usuario
- D1: licencia (AGPL-3.0 vs MIT/Apache-2.0).
- D2: proveedor del VPS y si existe requisito de ubicación de datos.
- D3: dominio y proveedor DNS.
- D4: ¿el frontend sigue en Angular (reutilizar componentes) o se evalúa otra opción? Recomendación: Angular, para reutilizar UI y conocimiento.
- D5: ¿la versión open source debe convivir con v2 (sincronización legacy) o arranca desde cero por institución?
