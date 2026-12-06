# Infra Terraform/OpenTofu del VPS de laboratorio

Crea en Hetzner Cloud un VPS (Ubuntu 24.04) listo para el stack del lab con Docker: llave SSH, firewall, IPv4 fija, volumen aparte para Postgres y cloud-init. DNS opcional en Cloudflare. Spec: `docs/lab/02-spec-terraform-vps.md`.

## Requisitos
- Docker (las herramientas corren en contenedores: `ghcr.io/opentofu/opentofu` y `ghcr.io/terraform-linters/tflint`, versiones fijas en el `Makefile`).
- Compatible con OpenTofu >= 1.8 y Terraform >= 1.9. Para usar Terraform, cambia `TOFU_IMAGE` por `hashicorp/terraform:<version>`.
- Cuenta Hetzner con un proyecto y un token de lectura/escritura.

## Tokens (solo variables de entorno)
```
export HCLOUD_TOKEN=...            # siempre
export CLOUDFLARE_API_TOKEN=...    # solo si usas DNS (cloudflare_zone_id != "")
```
Nunca los pongas en `.tfvars` ni en el repo. Con estado remoto, también `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` (ver `backend.tf`).

## Flujo
```
cp envs/lab.tfvars.example envs/lab.tfvars   # editar ssh_public_key y admin_cidrs
make tf-init ENV=lab
make tf-fmt tf-validate tf-lint
make tf-plan ENV=lab
make tf-apply ENV=lab
make tf-destroy ENV=lab
```
Desde la raíz del repo: `make -C infra/terraform tf-plan ENV=lab`.

Tras `apply`, cloud-init tarda unos minutos; el servidor está listo cuando existe `/opt/open-sicaad/READY`
(`ssh deploy@<ipv4> test -f /opt/open-sicaad/READY`).

## Notas de seguridad
- Firewall Hetzner: 80/443 y ICMP abiertos; 22 solo desde `admin_cidrs` (obligatorio, sin `0.0.0.0/0`).
- El volumen de datos tiene `prevent_destroy`: `tf-destroy` fallará mientras exista; para borrarlo hay que quitar el bloque `lifecycle` a propósito. La IP primaria tiene `auto_delete = false` y sobrevive al servidor, pero `destroy` también la elimina.
- SSH: el CIDR se controla solo en el firewall de Hetzner (Terraform, `admin_cidrs`). ufw permite `22/tcp` con rate limit (`ufw limit`) para no desincronizarse: como `user_data` está en `ignore_changes`, cambiar `admin_cidrs` solo actualiza el firewall de Hetzner.
- El volumen se monta con `nofail`; Docker declara `RequiresMountsFor=/mnt/pgdata`, así que no arranca (y Postgres no escribe en el disco raíz) si el volumen falta. `READY` solo se escribe con el volumen montado. Nunca se formatea el volumen desde cloud-init.
- Estado remoto: `use_lockfile` requiere escrituras condicionales en el bucket; verifica soporte (Hetzner Object Storage podría no tenerlo; R2/S3 sí).
- Docker publica puertos saltándose ufw; el firewall de Hetzner es la barrera real. No publiques Postgres/Valkey.
- `user_data` está en `ignore_changes` para que editar cloud-init no recree el servidor.
- El estado local contiene datos sensibles: no se versiona (`.gitignore`). Usa backend remoto para trabajo en equipo.

## Costos aproximados (verificar en la web de Hetzner)
Un servidor de 4 vCPU / 8 GB (cpx31) suele costar del orden de 15-20 EUR/mes, más ~0.05 EUR/GB/mes de volumen y un pequeño cargo por IPv4. Antes del plan verifica que `cpx31` siga disponible en la ubicación (podría estar retirado en fsn1): `hcloud server-type list` y `hcloud datacenter describe fsn1`. Los precios y tipos disponibles cambian por ubicación: confirma antes de aplicar.
