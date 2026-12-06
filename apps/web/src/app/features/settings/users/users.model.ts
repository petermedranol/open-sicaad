/** Contrato de docs/users/03-spec-users.md. */
export type UserStatus = 'active' | 'inactive' | 'invited' | 'deleted';

/** Qué puede hacer el actor sobre este usuario (calculado en el servidor; el front solo lo respeta). */
export interface UserCan {
  edit_name: boolean;
  edit_email_campus: boolean;
  deactivate: boolean;
  reactivate: boolean;
  resend_invitation: boolean;
  send_password_reset: boolean;
  revoke_sessions: boolean;
  delete: boolean;
  restore: boolean;
}

export interface UserRow {
  id: number;
  name: string;
  email: string;
  is_active: boolean;
  status: UserStatus;
  institution: { id: number; short_name: string };
  campus: { id: number; code: string; name: string } | null;
  last_login_at: string | null;
  created_at: string;
  can: UserCan;
}

export interface CampusOption {
  id: number;
  code: string;
  name: string;
}

export interface UserInput {
  name: string;
  email?: string;
  campus_id?: number | null;
  institution_id?: number;
}

/** Niveles por prioridad (spec 01): para mostrar u ocultar controles; el backend decide siempre. */
export const LEVEL_RANK: Record<string, number> = { reader: 1, operator: 2, administrator: 3, super_admin: 4, platform_admin: 5 };
export const levelRank = (key: string | null | undefined): number => LEVEL_RANK[key ?? ''] ?? 0;
