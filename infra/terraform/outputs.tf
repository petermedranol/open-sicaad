output "ipv4" {
  description = "IPv4 pública fija del servidor."
  value       = hcloud_primary_ip.ipv4.ip_address
}

output "ipv6" {
  description = "IPv6 pública del servidor (primera dirección de la /64)."
  value       = hcloud_server.this.ipv6_address
}

output "ssh_command" {
  description = "Comando SSH para entrar como deploy."
  value       = "ssh deploy@${hcloud_primary_ip.ipv4.ip_address}"
}

output "volume_mount_path" {
  description = "Ruta donde se monta el volumen de datos de Postgres."
  value       = "/mnt/pgdata"
}

output "url" {
  description = "URL pública del lab."
  value       = var.domain != "" ? "https://${var.domain}" : "https://${hcloud_primary_ip.ipv4.ip_address}"
}
