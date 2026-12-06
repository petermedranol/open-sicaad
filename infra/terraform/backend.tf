# Por defecto el estado es local (nunca versionar *.tfstate: puede contener secretos).
# Para estado remoto con bloqueo, descomentar y adaptar (Hetzner Object Storage / Cloudflare R2).
# Credenciales por env vars: AWS_ACCESS_KEY_ID / AWS_SECRET_ACCESS_KEY.
#
# terraform {
#   backend "s3" {
#     bucket = "open-sicaad-tfstate"
#     key    = "lab/terraform.tfstate"
#     region = "us-east-1" # valor requerido pero ignorado por proveedores no-AWS
#
#     endpoints = {
#       s3 = "https://fsn1.your-objectstorage.com" # R2: https://<account_id>.r2.cloudflarestorage.com
#     }
#
#     # Bloqueo nativo en S3 (Terraform >= 1.10, OpenTofu >= 1.10). Requiere escrituras
#     # condicionales (If-None-Match): verifica que tu bucket lo soporte (Hetzner Object
#     # Storage podría no hacerlo; R2/AWS S3 sí) o no tendrás bloqueo real.
#     use_lockfile = true
#
#     skip_credentials_validation = true
#     skip_region_validation      = true
#     skip_requesting_account_id  = true
#     skip_metadata_api_check     = true
#     skip_s3_checksum            = true
#     use_path_style              = true
#   }
# }
