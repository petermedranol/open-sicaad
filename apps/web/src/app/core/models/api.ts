export interface User {
  id: number;
  name: string;
  email: string;
}

export interface AuthConfig {
  captcha: { driver: 'none' | 'turnstile' | 'hcaptcha'; site_key: string | null };
  password_min: number;
  branding: { institution_name: string | null; logo_url: string | null } | null;
}

export type LoginResponse = { two_factor_required: false; user: User } | { two_factor_required: true };

export interface MeResponse {
  user: User;
  /** Nivel más alto del usuario en cualquier menú: solo para mostrar (el acceso real lo decide el backend). */
  max_level: { key: string; name: string } | null;
  institution: { id: number; name: string; short_name?: string | null; slug?: string } | null;
  campus: { id: number; name: string; code?: string | null } | null;
  two_factor: { enabled: boolean; required: boolean; satisfied: boolean };
}

export interface MenuNode {
  key: string;
  label: string;
  icon: string | null;
  route: string | null;
  level: string | null;
  /** Menú "self": visible para todo usuario autenticado, sin fila de acceso. */
  is_self: boolean;
  children: MenuNode[];
}

export interface ApiMessage {
  message: string;
}

export interface TwoFactorSetup {
  qr_svg: string;
  secret: string;
}

export interface RecoveryCodes {
  recovery_codes: string[];
}

export interface ActiveSession {
  id: string;
  ip: string;
  browser: string;
  last_activity: string;
  is_current: boolean;
}

/** Cuerpo de error del backend (422/410/423/429...). */
export interface ApiError {
  message?: string;
  code?: string;
  captcha_required?: boolean;
  errors?: Record<string, string[]>;
}
