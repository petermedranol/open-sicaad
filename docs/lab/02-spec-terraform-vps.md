# 02 — Spec: Terraform para el VPS de laboratorio

Objetivo: con `make tf-plan ENV=lab` se ve el plan para crear un VPS listo para correr el stack del lab con Docker. Contexto: `00-analisis-y-recomendaciones.md` §5.

## Alcance
- Proveedor por defecto: **Hetzner Cloud** (`hetznercloud/hcloud`). DNS opcional con **Cloudflare** (`cloudflare/cloudflare`, v5: recurso `cloudflare_dns_record`), activado solo si `cloudflare_zone_id != ""` (usar `count`).
- Compatible con **Terraform ≥ 1.9 y OpenTofu ≥ 1.8** (OpenTofu es MPL, va mejor con un proyecto open source). Sin funciones exclusivas de uno de los dos.
- **No hacer `apply`** ni crear recursos reales. Solo `fmt`, `init -backend=false`, `validate` y, si se puede sin token, `tflint`.
- Todo corre en Docker (la herramienta no está en el host): imagen con versión fija de `ghcr.io/opentofu/opentofu` o `hashicorp/terraform`, montando el directorio. Mismo patrón para `tflint` (`ghcr.io/terraform-linters/tflint`, versión fija).
- Solo crear/editar archivos dentro de `infra/terraform/`, `docs/lab/` y agregar targets `tf-*` al `Makefile` de la raíz **sin tocar los targets existentes** (otro agente lo está escribiendo; si aún no existe, crea `infra/terraform/Makefile` y anótalo).

## Estructura
```
infra/terraform/
├── versions.tf          required_version + providers con versión fija (~>)
├── backend.tf           backend "s3" comentado con ejemplo para un bucket S3 compatible (Hetzner Object Storage / R2) con lockfile; por default estado local
├── variables.tf         con validaciones (nombre, tipo de servidor, ubicación, IPs admin en CIDR)
├── main.tf              hcloud_ssh_key, hcloud_firewall, hcloud_primary_ip (v4), hcloud_volume (datos Postgres, ext4, automount), hcloud_server con user_data
├── dns.tf               registro A (y AAAA si hay IPv6) condicional
├── outputs.tf           ipv4, ipv6, ssh_command, volume_mount_path, url
├── cloud-init.yaml.tftpl
├── envs/lab.tfvars.example
├── .tflint.hcl
└── README.md            requisitos, tokens (HCLOUD_TOKEN, CLOUDFLARE_API_TOKEN como env vars), flujo plan/apply/destroy, costos aproximados a verificar en la web del proveedor
```

## Requisitos de seguridad
- Firewall: 80/443 abiertos; 22 solo desde `admin_cidrs` (lista, sin default abierto `0.0.0.0/0`); ICMP permitido. Nada más.
- `prevent_destroy` en el volumen de datos (`lifecycle`).
- Tokens nunca en archivos: solo env vars. `.gitignore` en `infra/terraform/` para `*.tfstate*`, `.terraform/`, `*.tfvars` (excepto `*.example`), `crash.log`.
- `labels` en todos los recursos (`project=open-sicaad`, `env=<env>`).

## cloud-init
- Usuario `deploy` con la llave SSH, sudo sin contraseña, en grupo docker.
- `ssh`: sin root ni login por contraseña (`PermitRootLogin no`, `PasswordAuthentication no`).
- Paquetes: Docker Engine + compose plugin desde el repo oficial de Docker, ufw (mismo esquema que el firewall), fail2ban, unattended-upgrades.
- Montar el volumen en `/mnt/pgdata` (vía `/dev/disk/by-id/scsi-0HC_Volume_<id>`), crear `/opt/open-sicaad` propiedad de `deploy`.
- Swap de 2 GB.
- Al final escribir `/opt/open-sicaad/READY`.

## Make
`tf-init`, `tf-fmt`, `tf-validate`, `tf-lint`, `tf-plan` (requiere `HCLOUD_TOKEN`), `tf-apply`, `tf-destroy`, con `ENV ?= lab` y `-var-file=envs/$(ENV).tfvars`.

## Entrega
Agregar `## Resultado` a este archivo: archivos, versiones de imágenes y providers, comandos → resultado, desviaciones, lo no verificado (el `plan` real requiere token).

## Resultado
**Archivos** (todos en `infra/terraform/`): `versions.tf`, `backend.tf`, `variables.tf`, `main.tf`, `dns.tf`, `outputs.tf`, `cloud-init.yaml.tftpl`, `envs/lab.tfvars.example`, `.tflint.hcl`, `.gitignore`, `README.md`, `.terraform.lock.hcl` (generado; conviene versionarlo) y `Makefile` propio con los targets `tf-*` (el Makefile raíz no existía; el raíz puede delegar con `make -C infra/terraform`).

**Versiones:** OpenTofu `ghcr.io/opentofu/opentofu:1.10.6`; tflint `ghcr.io/terraform-linters/tflint:v0.59.1` (plugin `terraform` embebido, preset recommended). Providers: `hetznercloud/hcloud ~> 1.52` (resuelto 1.71.0), `cloudflare/cloudflare ~> 5.0` (resuelto 5.30.0). `required_version >= 1.8.0`.

**Comandos -> resultado** (todos en Docker): `tf-fmt` (fmt -check) pasó; `tf-validate` (init -backend=false + validate) pasó sin warnings; `tf-lint` pasó sin hallazgos; prueba negativa con `admin_cidrs=["0.0.0.0/0"]` rechazada por la validación.

**Desviaciones:**
- Volumen: `format = "ext4"` con `hcloud_volume_attachment` (`automount = false`); cloud-init lo monta en `/mnt/pgdata` por `by-id` y espera hasta 5 min a que aparezca el dispositivo.
- `hcloud_server.user_data` en `ignore_changes` para que editar cloud-init no recree el servidor.
- `required_version >= 1.8.0` (piso de OpenTofu) en lugar de 1.9 para no excluir OpenTofu 1.8; no se usan funciones posteriores. `use_lockfile` del backend S3 comentado requiere OpenTofu/Terraform >= 1.10.
- ufw abre 22 solo desde `admin_cidrs` (se pasan al template).
- Existe un precondition en `dns.tf` que exige `domain` si hay zona.

**No verificado:** `plan`/`apply` reales (requieren `HCLOUD_TOKEN`), disponibilidad y precio de `cpx31`, ejecución real de cloud-init (Docker, ufw, montaje del volumen, `READY`), compatibilidad con Terraform (solo se probó OpenTofu), tflint con reglas del ruleset de Hetzner (no existe), el tipo de `public_net.ipv4` con IP primaria en un apply real.

### Revisión 2
Cambios aplicados tras la revisión cruzada (en `infra/terraform/`):
- `cloud-init.yaml.tftpl`: un único bloque `runcmd` con `set -e`. Sin `mkfs`: si `blkid -t TYPE=ext4` falla, aborta sin formatear. Tras `mount -a` exige `mountpoint -q /mnt/pgdata`, y `READY` solo se escribe si sigue montado. Drop-in `docker.service.d/10-pgdata.conf` (`RequiresMountsFor=/mnt/pgdata`) + `daemon-reload` antes de instalar Docker; `nofail` se mantiene en fstab.
- ufw: `ufw limit 22/tcp`; el CIDR SSH queda solo en el firewall de Hetzner (se quitó `admin_cidrs` del template y de `main.tf`). Documentado en README.
- sshd: drop-in `00-hardening.conf` y `sshd -t` antes del restart. `ssh_public_key` renderizada con `jsonencode`.
- `admin_cidrs`: prefijo mínimo /8 (IPv4) y /16 (IPv6).
- `versions.tf`: hcloud `>= 1.58, < 2.0` (resuelto 1.71.0). `backend.tf` y README: nota sobre soporte de escrituras condicionales para `use_lockfile`; README: verificar `cpx31` con `hcloud server-type list` / `hcloud datacenter describe fsn1` (default sin cambiar).
- Verificación (Docker): `fmt -check`, `validate` y `tflint` pasan; validaciones de CIDR probadas (/7 y /15 rechazados, /32 y IPv6 /32 aceptados); template renderizado con `tofu console` y una llave con `: ` y `#`, YAML válido con `yaml.safe_load` y `sh -n` del script de runcmd OK; sin `mkfs` en el render. Sin ejecución real de cloud-init.
