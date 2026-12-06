//! Regla 12: `can` por registro, calculado en UN solo lugar (`users::can::compute`). Prueba pura (sin base de
//! datos): construye el contexto del actor a mano y recorre nivel por nivel y estado por estado.

use app::auth::access::{AccessContext, Grant, Level, Target};
use app::users::MENU;
use app::users::can::{Can, Subject, compute};

fn catalog() -> Vec<Level> {
    [
        ("reader", 10),
        ("operator", 20),
        ("administrator", 30),
        ("super_admin", 40),
        ("platform_admin", 50),
    ]
    .into_iter()
    .map(|(key, priority)| Level {
        key: key.to_owned(),
        name: key.to_owned(),
        priority,
    })
    .collect()
}

/// Actor 1 de la institución 1 / plantel 10 con `level` en `settings.users`.
fn actor(level: &str) -> AccessContext {
    let catalog = catalog();
    let level = catalog.iter().find(|l| l.key == level).cloned();
    AccessContext {
        user_id: 1,
        institution_id: Some(1),
        campus_id: Some(10),
        grants: vec![Grant {
            menu_key: MENU.to_owned(),
            menu_active: true,
            is_self: false,
            level,
        }],
        catalog,
    }
}

fn subject(id: i64, campus: Option<i64>, max_priority: i32) -> Subject {
    Subject {
        target: Target {
            id,
            institution_id: 1,
            campus_id: campus,
            max_priority,
        },
        is_active: true,
        deleted: false,
        invitation_pending: false,
    }
}

#[test]
fn each_level_unlocks_exactly_its_actions() {
    let target = subject(2, Some(10), 10);
    let expect = |level: &str| compute(&actor(level), &target);
    assert_eq!(expect("reader"), Can::NONE);
    assert_eq!(
        expect("operator"),
        Can {
            edit_name: true,
            ..Can::NONE
        }
    );
    let admin = expect("administrator");
    assert!(admin.edit_name && admin.edit_email_campus && admin.deactivate && admin.revoke_sessions);
    assert!(admin.send_password_reset && !admin.reactivate && !admin.resend_invitation);
    assert!(!admin.delete && !admin.restore);
    let super_admin = expect("super_admin");
    assert!(super_admin.delete && !super_admin.restore);
}

#[test]
fn state_decides_between_the_paired_actions() {
    let admin = actor("administrator");
    let mut inactive = subject(2, Some(10), 10);
    inactive.is_active = false;
    let can = compute(&admin, &inactive);
    assert!(can.reactivate && !can.deactivate && !can.send_password_reset && !can.resend_invitation);

    let mut invited = subject(2, Some(10), 10);
    invited.invitation_pending = true;
    let can = compute(&admin, &invited);
    assert!(can.resend_invitation && !can.send_password_reset);
}

#[test]
fn deleted_users_only_offer_restore_to_super_admin() {
    let mut deleted = subject(2, Some(10), 10);
    deleted.deleted = true;
    deleted.is_active = false;
    assert_eq!(compute(&actor("administrator"), &deleted), Can::NONE);
    assert_eq!(
        compute(&actor("super_admin"), &deleted),
        Can {
            restore: true,
            ..Can::NONE
        }
    );
}

#[test]
fn scope_and_hierarchy_leave_nothing() {
    // Otro plantel, sin ser super_admin: fuera de alcance.
    assert_eq!(compute(&actor("administrator"), &subject(2, Some(11), 10)), Can::NONE);
    // Plantel propio pero con nivel mayor (administrator = 30 > operator = 20): jerarquía.
    assert_eq!(compute(&actor("operator"), &subject(2, Some(10), 30)), Can::NONE);
    // Mismo nivel sí se gestiona; "toda la institución" (sin plantel) solo lo ve super_admin+.
    assert!(compute(&actor("operator"), &subject(2, Some(10), 20)).edit_name);
    assert_eq!(compute(&actor("administrator"), &subject(2, None, 10)), Can::NONE);
    assert!(compute(&actor("super_admin"), &subject(2, None, 10)).edit_name);
}

#[test]
fn nobody_gets_self_harm_actions() {
    let can = compute(&actor("super_admin"), &subject(1, Some(10), 40));
    assert!(can.edit_name && can.send_password_reset);
    assert!(!can.deactivate && !can.reactivate && !can.revoke_sessions && !can.delete && !can.edit_email_campus);
}

#[test]
fn an_actor_without_a_grant_can_do_nothing() {
    let mut ctx = actor("super_admin");
    ctx.grants[0].level = None;
    assert_eq!(compute(&ctx, &subject(2, Some(10), 10)), Can::NONE);
}
