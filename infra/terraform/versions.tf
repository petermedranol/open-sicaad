terraform {
  # Compatible con OpenTofu >= 1.8 y Terraform >= 1.9 (sin funciones exclusivas; 1.8 es el piso común de OpenTofu).
  required_version = ">= 1.8.0"

  required_providers {
    hcloud = {
      source  = "hetznercloud/hcloud"
      version = ">= 1.58, < 2.0"
    }
    cloudflare = {
      source  = "cloudflare/cloudflare"
      version = "~> 5.0"
    }
  }
}

# Tokens solo por variable de entorno: HCLOUD_TOKEN y CLOUDFLARE_API_TOKEN.
provider "hcloud" {}

provider "cloudflare" {}
