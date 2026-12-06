variable "env" {
  description = "Nombre del entorno (se usa en nombres y labels)."
  type        = string
  default     = "lab"

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{1,14}$", var.env))
    error_message = "env debe ser minúsculas/dígitos/guiones, 2-15 caracteres, iniciando con letra."
  }
}

variable "name" {
  description = "Prefijo de nombre para los recursos."
  type        = string
  default     = "open-sicaad"

  validation {
    condition     = can(regex("^[a-z][a-z0-9-]{1,30}[a-z0-9]$", var.name))
    error_message = "name debe ser un hostname válido en minúsculas (3-32 caracteres)."
  }
}

variable "server_type" {
  description = "Tipo de servidor Hetzner (4 vCPU / 8 GB alcanza para el lab). Verificar disponibilidad y precio en la web del proveedor."
  type        = string
  default     = "cpx31"

  validation {
    condition     = can(regex("^[a-z]{2,4}[0-9]{2}$", var.server_type))
    error_message = "server_type debe tener formato Hetzner, p. ej. cpx31, cx32, ccx23."
  }
}

variable "location" {
  description = "Ubicación Hetzner."
  type        = string
  default     = "fsn1"

  validation {
    condition     = contains(["fsn1", "nbg1", "hel1", "ash", "hil", "sin"], var.location)
    error_message = "location debe ser una de: fsn1, nbg1, hel1, ash, hil, sin."
  }
}

variable "image" {
  description = "Imagen del sistema operativo."
  type        = string
  default     = "ubuntu-24.04"
}

variable "ssh_public_key" {
  description = "Llave pública SSH para el usuario deploy."
  type        = string

  validation {
    condition     = can(regex("^(ssh-(ed25519|rsa)|ecdsa-sha2-nistp[0-9]+) ", var.ssh_public_key))
    error_message = "ssh_public_key debe ser una llave pública SSH en formato OpenSSH."
  }
}

variable "admin_cidrs" {
  description = "CIDRs con acceso SSH (22). Obligatorio; no se permite abrir al mundo."
  type        = list(string)

  validation {
    condition     = length(var.admin_cidrs) > 0
    error_message = "admin_cidrs no puede estar vacío."
  }

  validation {
    condition     = alltrue([for c in var.admin_cidrs : can(cidrhost(c, 0))])
    error_message = "Todos los elementos de admin_cidrs deben ser CIDR válidos (p. ej. 203.0.113.7/32)."
  }

  validation {
    condition = alltrue([
      for c in var.admin_cidrs :
      !can(cidrhost(c, 0)) ? false : (strcontains(c, ":") ? tonumber(split("/", c)[1]) >= 16 : tonumber(split("/", c)[1]) >= 8)
    ])
    error_message = "Prefijo mínimo permitido: /8 en IPv4 y /16 en IPv6."
  }

  validation {
    condition     = !anytrue([for c in var.admin_cidrs : contains(["0.0.0.0/0", "::/0"], c)])
    error_message = "admin_cidrs no puede incluir 0.0.0.0/0 ni ::/0."
  }
}

variable "volume_size_gb" {
  description = "Tamaño del volumen de datos de Postgres (GB)."
  type        = number
  default     = 20

  validation {
    condition     = var.volume_size_gb >= 10 && var.volume_size_gb <= 10240
    error_message = "volume_size_gb debe estar entre 10 y 10240."
  }
}

variable "swap_size_gb" {
  description = "Tamaño del swap (GB)."
  type        = number
  default     = 2
}

variable "cloudflare_zone_id" {
  description = "Zona de Cloudflare. Vacío = no se crean registros DNS."
  type        = string
  default     = ""
}

variable "domain" {
  description = "Nombre DNS completo (p. ej. lab.example.org). Requerido si cloudflare_zone_id no está vacío."
  type        = string
  default     = ""
}

variable "dns_proxied" {
  description = "Proxy de Cloudflare (nube naranja) para los registros."
  type        = bool
  default     = false
}
