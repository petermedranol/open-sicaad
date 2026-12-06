use laravel::console::{Console, command};

use crate::auth::bootstrap::{self, Bootstrap};
use crate::auth::seed;

/// Crea el PRIMER platform_admin (y la primera institución si falta) con contraseña generada, que se muestra
/// una sola vez. Solo funciona si no existe ningún platform_admin; los demás se crean desde la UI.
/// Idempotente: si ya existe uno, no hace nada.
#[command("open-sicaad:create-platform-admin")]
pub async fn create_platform_admin(
    /// Correo del platform_admin.
    #[arg(long, default_value = "admin@example.org")]
    email: String,
    /// Nombre del platform_admin.
    #[arg(long, default_value = "Administrador de plataforma")]
    name: String,
    /// Institución de arranque (se crea si no existe; sin valor, la primera existente o "Institución principal").
    #[arg(long)]
    institution: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    seed::reference_data().await?;
    match bootstrap::create_first_platform_admin(&email, &name, institution.as_deref()).await? {
        Bootstrap::Created { password, .. } => {
            let email = email.trim().to_lowercase();
            console.success(format!("platform_admin creado: {email}"));
            console.line(format!("{email} {password}"));
        }
        Bootstrap::AlreadyExists => {
            console.info("Ya existe un platform_admin; los demás solo se crean desde la interfaz. No se cambió nada.");
        }
        Bootstrap::EmailTaken => {
            console.error(format!("{email} ya pertenece a otro usuario."));
            return Err(laravel::abort_with(500, "correo en uso"));
        }
    }
    Ok(())
}
