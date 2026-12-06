locals {
  dns_enabled = var.cloudflare_zone_id != ""
}

resource "cloudflare_dns_record" "a" {
  count = local.dns_enabled ? 1 : 0

  zone_id = var.cloudflare_zone_id
  name    = var.domain
  type    = "A"
  content = hcloud_primary_ip.ipv4.ip_address
  ttl     = 1
  proxied = var.dns_proxied
  comment = "open-sicaad ${var.env}"

  lifecycle {
    precondition {
      condition     = var.domain != ""
      error_message = "Define domain cuando cloudflare_zone_id no está vacío."
    }
  }
}

resource "cloudflare_dns_record" "aaaa" {
  count = local.dns_enabled ? 1 : 0

  zone_id = var.cloudflare_zone_id
  name    = var.domain
  type    = "AAAA"
  content = hcloud_server.this.ipv6_address
  ttl     = 1
  proxied = var.dns_proxied
  comment = "open-sicaad ${var.env}"
}
