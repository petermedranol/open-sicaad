locals {
  prefix = "${var.name}-${var.env}"
  labels = {
    project = "open-sicaad"
    env     = var.env
  }
}

resource "hcloud_ssh_key" "deploy" {
  name       = "${local.prefix}-deploy"
  public_key = var.ssh_public_key
  labels     = local.labels
}

resource "hcloud_firewall" "this" {
  name   = "${local.prefix}-fw"
  labels = local.labels

  rule {
    description = "HTTP"
    direction   = "in"
    protocol    = "tcp"
    port        = "80"
    source_ips  = ["0.0.0.0/0", "::/0"]
  }

  rule {
    description = "HTTPS"
    direction   = "in"
    protocol    = "tcp"
    port        = "443"
    source_ips  = ["0.0.0.0/0", "::/0"]
  }

  rule {
    description = "SSH solo desde admin_cidrs"
    direction   = "in"
    protocol    = "tcp"
    port        = "22"
    source_ips  = var.admin_cidrs
  }

  rule {
    description = "ICMP"
    direction   = "in"
    protocol    = "icmp"
    source_ips  = ["0.0.0.0/0", "::/0"]
  }
}

resource "hcloud_primary_ip" "ipv4" {
  name        = "${local.prefix}-ipv4"
  type        = "ipv4"
  location    = var.location
  auto_delete = false
  labels      = local.labels
}

resource "hcloud_volume" "pgdata" {
  name     = "${local.prefix}-pgdata"
  size     = var.volume_size_gb
  location = var.location
  format   = "ext4"
  labels   = local.labels

  lifecycle {
    prevent_destroy = true
  }
}

resource "hcloud_server" "this" {
  name         = "${local.prefix}-vps"
  server_type  = var.server_type
  image        = var.image
  location     = var.location
  ssh_keys     = [hcloud_ssh_key.deploy.id]
  firewall_ids = [hcloud_firewall.this.id]
  labels       = local.labels

  public_net {
    ipv4_enabled = true
    ipv4         = hcloud_primary_ip.ipv4.id
    ipv6_enabled = true
  }

  user_data = templatefile("${path.module}/cloud-init.yaml.tftpl", {
    hostname       = "${local.prefix}-vps"
    ssh_public_key = var.ssh_public_key
    volume_id      = hcloud_volume.pgdata.id
    swap_size_gb   = var.swap_size_gb
  })

  lifecycle {
    ignore_changes = [user_data]
  }
}

# automount=false: el montaje en /mnt/pgdata lo hace cloud-init (ruta estable).
resource "hcloud_volume_attachment" "pgdata" {
  volume_id = hcloud_volume.pgdata.id
  server_id = hcloud_server.this.id
  automount = false
}
