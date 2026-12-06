use laravel::db::seeder;

/// Datos de referencia (niveles de acceso y menús base) e institución demo. Sin usuarios:
/// las contraseñas se generan en `open-sicaad:seed-demo` y `open-sicaad:create-admin`.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    crate::auth::seed::reference_data().await?;
    crate::auth::seed::demo_institution().await?;
    Ok(())
}
