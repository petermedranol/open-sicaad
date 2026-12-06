//! `can` por registro (spec 03 regla 12): el ÚNICO lugar donde se decide qué puede hacer el actor sobre un
//! usuario. La lista, el detalle y las respuestas de las acciones lo usan; las acciones vuelven a validar.

use serde::Serialize;

use super::MENU;
use crate::auth::access::{AccessContext, Manage, Target, can_manage};

/// Lo que el actor puede hacer con el registro (lo calcula el servidor; el front solo lo respeta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Can {
    pub edit_name: bool,
    pub edit_email_campus: bool,
    pub deactivate: bool,
    pub reactivate: bool,
    pub resend_invitation: bool,
    pub send_password_reset: bool,
    pub revoke_sessions: bool,
    pub delete: bool,
    pub restore: bool,
}

impl Can {
    pub const NONE: Can = Can {
        edit_name: false,
        edit_email_campus: false,
        deactivate: false,
        reactivate: false,
        resend_invitation: false,
        send_password_reset: false,
        revoke_sessions: false,
        delete: false,
        restore: false,
    };
}

/// Estado del registro que influye en lo que se puede hacer.
#[derive(Debug, Clone, Copy)]
pub struct Subject {
    pub target: Target,
    pub is_active: bool,
    pub deleted: bool,
    /// Invitación enviada y aún no aceptada.
    pub invitation_pending: bool,
}

/// Reglas 1–8: nivel por acción, alcance y jerarquía (`can_manage`), sin auto-daño y estado del registro.
/// (La excepción dinámica "último platform_admin" la valida la acción: responde 409.)
pub fn compute(actor: &AccessContext, subject: &Subject) -> Can {
    if can_manage(actor, &subject.target, MENU) != Manage::Allowed {
        return Can::NONE;
    }
    let at_least = |level: &str| actor.allows(MENU, level);
    let own = actor.user_id == subject.target.id;
    if subject.deleted {
        return Can {
            restore: at_least("super_admin") && !own,
            ..Can::NONE
        };
    }
    let active = subject.is_active;
    Can {
        edit_name: at_least("operator"),
        // Quien cambia su propio correo o plantel se cerraría la sesión (y el traslado propio está prohibido).
        edit_email_campus: at_least("administrator") && !own,
        deactivate: at_least("administrator") && !own && active,
        reactivate: at_least("administrator") && !own && !active,
        resend_invitation: at_least("administrator") && active && subject.invitation_pending,
        send_password_reset: at_least("administrator") && active && !subject.invitation_pending,
        revoke_sessions: at_least("administrator") && !own,
        delete: at_least("super_admin") && !own,
        restore: false,
    }
}
