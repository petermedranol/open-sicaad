mod common;

use app::auth::accounts::{self, Actor, Outcome};
use app::auth::seed::{grant, grant_all};
use common::*;
use laravel::testing::prelude::*;

// Reglas 4, 13, 15, 19 (sin concurrencia), 26 (por concesión): operaciones de cuenta.

fn by(id: i64) -> Actor<'static> {
    Actor::trusted(id)
}

async fn is_active(id: i64) -> bool {
    laravel::db::query!("SELECT is_active FROM users WHERE id = {id}")
        .scalar::<bool>()
        .await
        .unwrap()
        .unwrap()
}

async fn audit_actions(entity_id: i64) -> Vec<String> {
    laravel::db::query!("SELECT action FROM audit_logs WHERE entity_id = {entity_id} ORDER BY id")
        .select_as::<String>()
        .await
        .unwrap()
}

#[laravel::test]
async fn deactivate_and_reactivate_respect_scope_hierarchy_and_never_self(_app: Application) -> laravel::Result<()> {
    let actor = campus_user("actor@example.org", "administrator", 0).await?;
    let reader = campus_user("reader@example.org", "reader", 0).await?;
    let equal = campus_user("equal@example.org", "administrator", 0).await?;
    let higher = campus_user("higher@example.org", "super_admin", 0).await?;
    let other_campus = campus_user("b@example.org", "reader", 1).await?;
    let foreign = foreign_user("f@example.org", "reader").await?;

    let version = |id: i64| async move {
        laravel::db::query!("SELECT auth_version FROM users WHERE id = {id}")
            .scalar::<i32>()
            .await
            .unwrap()
            .unwrap()
    };
    let before = version(reader).await;
    assert_eq!(accounts::set_active(by(actor), reader, false).await?, Outcome::Done);
    assert!(!is_active(reader).await);
    assert!(
        version(reader).await > before,
        "el trigger sube auth_version y cierra sesiones"
    );
    assert_eq!(accounts::set_active(by(actor), reader, true).await?, Outcome::Done);
    assert!(is_active(reader).await);
    assert_eq!(audit_actions(reader).await, ["deactivated", "reactivated"]);
    let changes = laravel::db::query!(
        "SELECT changes::text FROM audit_logs WHERE entity_id = {reader} AND action = 'deactivated'"
    )
    .scalar::<String>()
    .await?
    .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&changes)?,
        json!({ "is_active": [true, false] })
    );

    assert_eq!(accounts::set_active(by(actor), equal, false).await?, Outcome::Done); // mismo nivel: permitido
    assert_eq!(
        accounts::set_active(by(actor), higher, false).await?,
        Outcome::Forbidden
    );
    assert!(is_active(higher).await);
    // Fuera de alcance: 404 y nada cambia.
    assert_eq!(
        accounts::set_active(by(actor), other_campus, false).await?,
        Outcome::NotFound
    );
    assert_eq!(
        accounts::set_active(by(actor), foreign, false).await?,
        Outcome::NotFound
    );
    assert_eq!(
        accounts::set_active(by(actor), 999_999, false).await?,
        Outcome::NotFound
    );
    assert!(is_active(other_campus).await && is_active(foreign).await);
    // Nadie se desactiva ni elimina a sí mismo.
    assert_eq!(
        accounts::set_active(by(actor), actor, false).await?,
        Outcome::SelfAction
    );
    // Eliminar exige super_admin: un administrator recibe 403 por nivel; un super_admin, por ser él mismo.
    assert_eq!(accounts::soft_delete(by(actor), actor).await?, Outcome::Forbidden);
    let sup_self = bare("supself@example.org", None).await?;
    grant(sup_self, "settings.users", "super_admin").await?;
    assert_eq!(
        accounts::soft_delete(by(sup_self), sup_self).await?,
        Outcome::SelfAction
    );
    assert!(is_active(actor).await);
    // Un actor inactivo ya no puede operar (se relee dentro de la transacción).
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {actor}")
        .update()
        .await?;
    assert_eq!(
        accounts::set_active(by(actor), reader, false).await?,
        Outcome::Forbidden
    );
    Ok(())
}

#[laravel::test]
async fn soft_delete_marks_the_row_and_audits_without_physical_delete(_app: Application) -> laravel::Result<()> {
    let actor = bare("sup@example.org", None).await?;
    grant(actor, "settings.users", "super_admin").await?;
    let target = campus_user("t@example.org", "reader", 1).await?;
    assert_eq!(accounts::soft_delete(by(actor), target).await?, Outcome::Done);
    let (deleted, active) =
        laravel::db::query!("SELECT deleted_at IS NOT NULL, is_active FROM users WHERE id = {target}")
            .select_one()
            .await?
            .map(|r| {
                (
                    r.try_get::<bool>("?column?").unwrap(),
                    r.try_get::<bool>("is_active").unwrap(),
                )
            })
            .unwrap();
    assert!(deleted && !active);
    assert_eq!(audit_actions(target).await, ["deleted"]);
    // Ya no se puede operar sobre un borrado.
    assert_eq!(accounts::set_active(by(actor), target, true).await?, Outcome::NotFound);
    Ok(())
}

// Regla 19 (la verificación concurrente está en concurrency_access.rs).
#[laravel::test]
async fn the_last_effective_platform_admin_cannot_be_removed_by_any_operation(
    _app: Application,
) -> laravel::Result<()> {
    // `operator`: platform_admin SOLO en settings.users y settings.accesses: opera, pero no cuenta como
    // administración efectiva (le falta platform.institutions).
    let operator = bare("op@example.org", None).await?;
    grant(operator, "settings.users", "platform_admin").await?;
    grant(operator, "settings.accesses", "platform_admin").await?;
    let first = bare("p1@example.org", None).await?;
    grant_all(first, "platform_admin").await?;
    let second = bare("p2@example.org", None).await?;
    grant_all(second, "platform_admin").await?;

    // Con dos efectivos se puede quitar a uno...
    assert_eq!(accounts::set_active(by(operator), first, false).await?, Outcome::Done);
    // ...y al último no, por ninguna vía.
    assert_eq!(
        accounts::set_active(by(operator), second, false).await?,
        Outcome::LastEffectiveAdmin
    );
    assert_eq!(
        accounts::soft_delete(by(operator), second).await?,
        Outcome::LastEffectiveAdmin
    );
    assert_eq!(
        accounts::revoke_grant(by(operator), second, "settings.accesses").await?,
        Outcome::LastEffectiveAdmin
    );
    assert_eq!(
        accounts::set_grant(by(operator), second, "settings.accesses", Some("super_admin")).await?,
        Outcome::LastEffectiveAdmin
    );
    assert!(is_active(second).await);
    // Quitar concesiones que no forman la administración efectiva sí se puede.
    assert_eq!(
        accounts::revoke_grant(by(operator), second, "settings.users").await?,
        Outcome::Done
    );
    assert_eq!(
        accounts::set_grant(by(operator), second, "settings.accesses", Some("platform_admin")).await?,
        Outcome::Done
    );
    // Reactivar al primero devuelve la redundancia: ahora el segundo sí puede irse.
    assert_eq!(accounts::set_active(by(operator), first, true).await?, Outcome::Done);
    assert_eq!(accounts::set_active(by(operator), second, false).await?, Outcome::Done);
    // Mismo caso por `platform.institutions`: dos efectivos y uno le quita ese menú al otro; luego el que queda
    // no puede quitarse el suyo.
    let a = bare("a@example.org", None).await?;
    let b = bare("b@example.org", None).await?;
    for id in [a, b] {
        grant_all(id, "platform_admin").await?;
    }
    laravel::db::query!("UPDATE users SET is_active = false WHERE id IN ({first}, {second})")
        .update()
        .await?;
    assert_eq!(
        accounts::revoke_grant(by(a), b, "platform.institutions").await?,
        Outcome::Done
    );
    assert_eq!(
        accounts::revoke_grant(by(a), a, "platform.institutions").await?,
        Outcome::LastEffectiveAdmin
    );
    assert_eq!(
        accounts::set_grant(by(a), a, "platform.institutions", Some("administrator")).await?,
        Outcome::LastEffectiveAdmin
    );
    assert_eq!(
        accounts::revoke_grant(by(b), a, "settings.accesses").await?,
        Outcome::LastEffectiveAdmin
    );
    laravel::db::query!("UPDATE users SET is_active = true WHERE id = {first}")
        .update()
        .await?;
    // `users::deactivate` también la protege (queda `first` como único efectivo).
    laravel::db::query!("UPDATE users SET is_active = false WHERE id = {a}")
        .update()
        .await?;
    let err = app::auth::users::deactivate(first, None).await;
    assert!(
        err.is_err(),
        "users::deactivate debe respetar la última administración efectiva"
    );
    assert!(is_active(first).await);
    Ok(())
}

#[laravel::test]
async fn without_any_effective_admin_unrelated_operations_are_not_blocked(_app: Application) -> laravel::Result<()> {
    let actor = campus_user("actor@example.org", "administrator", 0).await?;
    let reader = campus_user("reader@example.org", "reader", 0).await?;
    assert_eq!(accounts::set_active(by(actor), reader, false).await?, Outcome::Done);
    Ok(())
}

// Regla 15: traslados.
#[laravel::test]
async fn transfers_need_origin_and_destination_in_scope_and_a_coherent_target(
    _app: Application,
) -> laravel::Result<()> {
    let (institution, a, b) = app::auth::seed::demo_institution().await?;
    let (other, other_campus) = other_institution().await?;
    let campus_admin = campus_user("ca@example.org", "administrator", 0).await?;
    let sup = bare("sup@example.org", None).await?;
    grant(sup, "settings.users", "super_admin").await?;
    let platform = bare("pl@example.org", None).await?;
    grant(platform, "settings.users", "platform_admin").await?;
    let mover = campus_user("mover@example.org", "reader", 0).await?;
    let higher = campus_user("higher@example.org", "super_admin", 0).await?;
    let in_b = campus_user("inb@example.org", "reader", 1).await?;
    let foreign = foreign_user("foreign@example.org", "reader").await?;

    let place = |id: i64| async move {
        laravel::db::query!("SELECT institution_id, campus_id FROM users WHERE id = {id}")
            .select_one()
            .await
            .unwrap()
            .map(|r| {
                (
                    r.try_get::<i64>("institution_id").unwrap(),
                    r.try_get::<Option<i64>>("campus_id").unwrap(),
                )
            })
            .unwrap()
    };

    // Nadie se traslada a sí mismo.
    assert_eq!(
        accounts::transfer(by(sup), sup, institution, Some(b)).await?,
        Outcome::SelfAction
    );
    // Administrador de plantel A: el destino B está fuera de su alcance (404) y el origen B también.
    assert_eq!(
        accounts::transfer(by(campus_admin), mover, institution, Some(b)).await?,
        Outcome::NotFound
    );
    assert_eq!(
        accounts::transfer(by(campus_admin), in_b, institution, Some(a)).await?,
        Outcome::NotFound
    );
    assert_eq!(place(mover).await, (institution, Some(a)));
    // Jerarquía: no mueve a quien tiene más nivel.
    assert_eq!(
        accounts::transfer(by(campus_admin), higher, institution, Some(a)).await?,
        Outcome::Done.max_forbidden()
    );
    // super_admin: de A a B dentro de su institución.
    assert_eq!(
        accounts::transfer(by(sup), mover, institution, Some(b)).await?,
        Outcome::Done
    );
    assert_eq!(place(mover).await, (institution, Some(b)));
    // ...y a "sin plantel" de la propia institución.
    assert_eq!(
        accounts::transfer(by(sup), mover, institution, None).await?,
        Outcome::Done
    );
    assert_eq!(place(mover).await, (institution, None));
    // Destino inexistente, incoherente (plantel de otra institución) o fuera de alcance: SIEMPRE la misma
    // respuesta (404), para cualquier actor, sin revelar si el destino existe.
    for actor in [sup, campus_admin, platform] {
        assert_eq!(
            accounts::transfer(by(actor), mover, institution, Some(other_campus)).await?,
            Outcome::NotFound
        );
        assert_eq!(
            accounts::transfer(by(actor), mover, 999_999, None).await?,
            Outcome::NotFound
        );
        assert_eq!(
            accounts::transfer(by(actor), mover, institution, Some(999_999)).await?,
            Outcome::NotFound
        );
    }
    assert_eq!(
        accounts::transfer(by(platform), mover, other, Some(a)).await?,
        Outcome::NotFound
    );
    // Otra institución existente: solo platform_admin la tiene en su alcance (super_admin también recibe 404).
    assert_eq!(
        accounts::transfer(by(sup), mover, other, Some(other_campus)).await?,
        Outcome::NotFound
    );
    assert_eq!(
        accounts::transfer(by(campus_admin), mover, other, Some(other_campus)).await?,
        Outcome::NotFound
    );
    assert_eq!(
        accounts::transfer(by(sup), foreign, institution, Some(a)).await?,
        Outcome::NotFound
    ); // origen fuera de alcance
    assert_eq!(place(mover).await, (institution, None));
    assert_eq!(
        accounts::transfer(by(platform), mover, other, Some(other_campus)).await?,
        Outcome::Done
    );
    assert_eq!(place(mover).await, (other, Some(other_campus)));
    // El historial guarda destino y origen del traslado.
    let row = laravel::db::query!(
        "SELECT institution_id, campus_id, origin_institution_id, origin_campus_id FROM audit_logs \
         WHERE entity_id = {mover} AND action = 'transferred' ORDER BY id DESC LIMIT 1"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<Option<i64>>("institution_id")?, Some(other));
    assert_eq!(row.try_get::<Option<i64>>("campus_id")?, Some(other_campus));
    assert_eq!(row.try_get::<Option<i64>>("origin_institution_id")?, Some(institution));
    assert_eq!(row.try_get::<Option<i64>>("origin_campus_id")?, None);
    Ok(())
}

trait ForbiddenHint {
    fn max_forbidden(self) -> Outcome;
}
impl ForbiddenHint for Outcome {
    /// Azúcar de lectura: el caso esperado de jerarquía.
    fn max_forbidden(self) -> Outcome {
        Outcome::Forbidden
    }
}

// D12 / regla 26 por concesión: nadie reparte más de lo que tiene.
#[laravel::test]
async fn grants_follow_nobody_gives_more_than_they_have(_app: Application) -> laravel::Result<()> {
    let actor = campus_user("actor@example.org", "administrator", 0).await?;
    grant(actor, "settings.accesses", "administrator").await?;
    grant(actor, "dashboard", "operator").await?;
    let target = campus_user("target@example.org", "reader", 0).await?;
    let foreign = foreign_user("f@example.org", "reader").await?;

    // Concede un menú que tiene, con nivel <= al suyo.
    assert_eq!(
        accounts::set_grant(by(actor), target, "dashboard", Some("operator")).await?,
        Outcome::Done
    );
    assert_eq!(
        accounts::set_grant(by(actor), target, "dashboard", Some("reader")).await?,
        Outcome::Done
    );
    // Más que lo que tiene en ese menú: no.
    assert_eq!(
        accounts::set_grant(by(actor), target, "dashboard", Some("administrator")).await?,
        Outcome::Forbidden
    );
    // Un menú que no tiene: no (aunque exista).
    assert_eq!(
        accounts::set_grant(by(actor), target, "platform.institutions", Some("reader")).await?,
        Outcome::Forbidden
    );
    // Revocar: con nivel suficiente sí; sin concesión previa, 404; menú/nivel inexistentes, 422.
    assert_eq!(
        accounts::revoke_grant(by(actor), target, "dashboard").await?,
        Outcome::Done
    );
    assert_eq!(
        accounts::revoke_grant(by(actor), target, "dashboard").await?,
        Outcome::NotFound
    );
    assert_eq!(
        accounts::set_grant(by(actor), target, "no.existe", Some("reader")).await?,
        Outcome::Invalid
    );
    assert_eq!(
        accounts::set_grant(by(actor), target, "dashboard", Some("inventado")).await?,
        Outcome::Invalid
    );
    // Tocar una concesión previa mayor que la suya (en ese menú): no.
    grant(target, "platform.institutions", "administrator").await?;
    assert_eq!(
        accounts::revoke_grant(by(actor), target, "platform.institutions").await?,
        Outcome::Forbidden
    );
    // Un objetivo con más nivel máximo que el actor (en cualquier menú): no se le toca nada.
    grant(target, "settings.users", "super_admin").await?;
    assert_eq!(
        accounts::set_grant(by(actor), target, "dashboard", Some("reader")).await?,
        Outcome::Forbidden
    );
    // Alcance: a un usuario de otra institución no se le toca (404).
    assert_eq!(
        accounts::set_grant(by(actor), foreign, "dashboard", Some("reader")).await?,
        Outcome::NotFound
    );
    // Auditoría: granted/changed/revoked con el menú en meta.
    let rows = laravel::db::query!(
        "SELECT action, meta->>'menu_key' AS menu, changes::text AS changes FROM audit_logs WHERE entity_type = 'access' AND entity_id = {target} ORDER BY id"
    )
    .select()
    .await?;
    let actions: Vec<String> = rows.iter().map(|r| r.try_get::<String>("action").unwrap()).collect();
    assert_eq!(actions, ["granted", "changed", "revoked"]);
    assert_eq!(rows[0].try_get::<String>("menu")?, "dashboard");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&rows[0].try_get::<String>("changes")?)?,
        json!({ "level": [null, "operator"] })
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&rows[1].try_get::<String>("changes")?)?,
        json!({ "level": ["operator", "reader"] })
    );
    Ok(())
}

// Regla 18: las escrituras releen al actor dentro de su transacción; un contexto viejo no autoriza nada.
#[laravel::test]
async fn writes_do_not_trust_a_stale_access_context(_app: Application) -> laravel::Result<()> {
    let actor = campus_user("actor@example.org", "administrator", 0).await?;
    let target = campus_user("t@example.org", "reader", 0).await?;
    let stale = app::auth::access::current(actor).await?; // cargado "al principio de la petición"
    assert!(stale.allows("settings.users", "administrator"));
    // Entre tanto le quitan el acceso al actor...
    laravel::db::query!("DELETE FROM menu_user_access WHERE user_id = {actor}")
        .delete()
        .await?;
    // ...y la operación (que relee en su transacción) lo rechaza aunque el contexto viejo lo permitiera.
    assert_eq!(accounts::set_active(by(actor), target, false).await?, Outcome::NotFound);
    assert!(is_active(target).await);
    Ok(())
}

// Regla 14/22 para auth_events: alcance HISTÓRICO (guardado al registrar el evento).
#[laravel::test]
async fn auth_events_keep_the_scope_at_the_time_of_the_event(app: Application) -> laravel::Result<()> {
    let platform = bare("pl@example.org", None).await?;
    grant(platform, "settings.users", "platform_admin").await?;
    let admin_a = bare("admin.a@example.org", Some(0)).await?;
    grant(admin_a, "settings.security-admin", "administrator").await?;
    let admin_b = bare("admin.b@example.org", Some(1)).await?;
    grant(admin_b, "settings.security-admin", "administrator").await?;
    let mover = campus_user("mover@example.org", "reader", 0).await?;
    let (_, _, b) = app::auth::seed::demo_institution().await?;
    let (institution, _, _) = app::auth::seed::demo_institution().await?;

    // Evento con la cuenta en el plantel A; luego se traslada a B; otro evento ya en B.
    login(&app, "mover@example.org", "contraseña-mala-1").await; // login_failed (user_id conocido)
    assert_eq!(
        accounts::transfer(by(platform), mover, institution, Some(b)).await?,
        Outcome::Done
    );
    login(&app, "mover@example.org", "contraseña-mala-2").await;

    let events_for = |email: &'static str| {
        let app = app.clone();
        async move {
            let session = signed_in(&app, email).await;
            let body = app
                .get("/api/admin/auth-events")
                .with_cookies_from(&session)
                .await
                .json();
            body.as_array()
                .unwrap()
                .iter()
                .filter(|e| e["email"] == "mover@example.org" && e["event"] == "login_failed")
                .count()
        }
    };
    // El administrador de A solo ve lo de antes del traslado; el de B, solo lo posterior.
    assert_eq!(events_for("admin.a@example.org").await, 1);
    assert_eq!(events_for("admin.b@example.org").await, 1);
    // Y el lugar guardado es el del momento del evento.
    let places = laravel::db::query!(
        "SELECT campus_id FROM auth_events WHERE email_normalized = 'mover@example.org' AND event = 'login_failed' ORDER BY id"
    )
    .select_as::<i64>()
    .await?;
    assert_eq!(places.len(), 2);
    assert_ne!(places[0], places[1]);
    Ok(())
}
