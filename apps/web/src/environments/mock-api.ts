/**
 * Mock del contrato HTTP de auth (docs/auth/01-spec-backend-auth.md, "Contrato HTTP").
 * SOLO entra al bundle con `ng build --configuration mock`; el build por defecto no lo importa.
 * Estado compartido entre pestañas del navegador vía cookies y localStorage (como una sesión real).
 *
 * Usuarios (contraseña `Password12345`):
 *  - ana@example.org     administrador, sin 2FA
 *  - twofa@example.org   con 2FA (código 123456, respaldo AAAA-BBBB-CCCC)
 *  - super@example.org   super_admin, 2FA obligatorio sin enrolar
 */
import { HttpErrorResponse, HttpEvent, HttpInterceptorFn, HttpRequest, HttpResponse } from '@angular/common/http';
import { Observable, delay, mergeMap, of, throwError } from 'rxjs';

const PASSWORD = 'Password12345';
const TOTP_CODE = '123456';
const RECOVERY = 'AAAA-BBBB-CCCC';
const SESSION_COOKIE = 'mock_session';
const CHALLENGE_COOKIE = 'mock_challenge';
const STATE_KEY = 'mock-api-state';

interface MockUser {
  id: number;
  name: string;
  email: string;
  level: { key: string; name: string };
  campus: { id: number; name: string } | null;
  tfRequired: boolean;
}

const USERS: MockUser[] = [
  { id: 1, name: 'Ana Gómez Rivera', email: 'ana@example.org', level: { key: 'administrator', name: 'Administrador' }, campus: { id: 1, name: 'Plantel Norte' }, tfRequired: false },
  { id: 2, name: 'Luis Ortega Pérez', email: 'twofa@example.org', level: { key: 'operator', name: 'Capturista' }, campus: { id: 2, name: 'Plantel Sur' }, tfRequired: false },
  { id: 3, name: 'Sofía Super Admin', email: 'super@example.org', level: { key: 'super_admin', name: 'Super administrador' }, campus: null, tfRequired: true },
];

interface State {
  tf: Record<number, boolean>; // 2FA habilitado por usuario
  passwords: Record<number, string>;
  confirmedAt: number;
  pendingSecret: boolean;
  otherSessions: boolean;
}

function readState(): State {
  try {
    const raw = localStorage.getItem(STATE_KEY);
    if (raw) return JSON.parse(raw) as State;
  } catch {
    /* sin almacenamiento */
  }
  return { tf: { 2: true }, passwords: {}, confirmedAt: 0, pendingSecret: false, otherSessions: true };
}
const writeState = (s: State) => {
  try {
    localStorage.setItem(STATE_KEY, JSON.stringify(s));
  } catch {
    /* sin almacenamiento */
  }
};

function cookie(name: string): string | null {
  const m = document.cookie.split('; ').find((c) => c.startsWith(name + '='));
  return m ? decodeURIComponent(m.slice(name.length + 1)) : null;
}
const setCookie = (name: string, value: string) => (document.cookie = `${name}=${encodeURIComponent(value)}; path=/; SameSite=Lax`);
const delCookie = (name: string) => (document.cookie = `${name}=; path=/; max-age=0`);

const ok = <T>(req: HttpRequest<unknown>, body: T | null, status = 200) => of(new HttpResponse({ url: req.url, status, body }));
const fail = (req: HttpRequest<unknown>, status: number, error: unknown) =>
  throwError(() => new HttpErrorResponse({ url: req.url, status, error, statusText: String(status) }));

const currentUser = (): MockUser | null => {
  const id = Number(cookie(SESSION_COOKIE));
  return USERS.find((u) => u.id === id) ?? (id >= 100 ? dirUser('', id) : null);
};

function me(u: MockUser, st: State) {
  const enabled = !!st.tf[u.id];
  return {
    user: { id: u.id, name: u.name, email: u.email },
    max_level: u.level,
    institution: { id: 1, name: 'Institución Demo', short_name: 'Demo', slug: 'demo' },
    campus: u.campus ? { ...u.campus, code: u.campus.name.slice(-5) } : null,
    two_factor: { enabled, required: u.tfRequired, satisfied: enabled },
  };
}

const leaf = (key: string, label: string, icon: string, route: string, is_self = false) => ({ key, label, icon, route, level: is_self ? 'reader' : 'reader', is_self, children: [] as unknown[] });
const MENUS = [
  leaf('dashboard', 'Inicio', 'home', '/dashboard', true),
  {
    key: 'settings', label: 'Configuración', icon: 'settings', route: '/settings', level: null, is_self: false,
    children: [
      leaf('settings.security', 'Seguridad', 'shield', '/settings/security', true),
      leaf('settings.users', 'Usuarios', 'users', '/settings/users'),
      leaf('settings.accesses', 'Accesos y perfiles', 'key', '/settings/accesses'),
    ],
  },
];

const body = (req: HttpRequest<unknown>) => (req.body ?? {}) as Record<string, string>;
const generic = (req: HttpRequest<unknown>) => fail(req, 422, { message: 'Credenciales inválidas' });
const newCodes = () => Array.from({ length: 10 }, (_, i) => `MOCK-${String(i + 1).padStart(4, '0')}-${Math.random().toString(36).slice(2, 6).toUpperCase()}`);
const QR = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 21 21" shape-rendering="crispEdges"><rect width="21" height="21" fill="#fff"/><path d="M0 0h7v7H0zM14 0h7v7h-7zM0 14h7v7H0zM9 1h3v2H9zM9 5h2v3H9zM8 9h5v2H8zM14 9h2v3h-2zM17 10h4v2h-4zM9 13h3v3H9zM14 14h3v2h-3zM18 16h3v3h-3zM12 18h4v3h-4z" fill="#202124"/></svg>';


// --- Directorio de usuarios (spec 03) --------------------------------------------------------------------------
const LEVEL_BY_RANK: Record<number, { key: string; name: string }> = {
  1: { key: 'reader', name: 'Lectura' }, 2: { key: 'operator', name: 'Capturista' }, 3: { key: 'administrator', name: 'Administrador' },
  4: { key: 'super_admin', name: 'Super administrador' }, 5: { key: 'platform_admin', name: 'Administrador de plataforma' },
};
const RANK_BY_KEY: Record<string, number> = { reader: 1, operator: 2, administrator: 3, super_admin: 4, platform_admin: 5 };
const CAMPUSES = [{ id: 1, code: 'N', name: 'Plantel Norte' }, { id: 2, code: 'S', name: 'Plantel Sur' }, { id: 3, code: 'C', name: 'Plantel Centro' }];

interface DirRow {
  id: number; name: string; email: string; campus_id: number | null; rank: number; is_active: boolean; deleted: boolean;
  accepted: boolean; last_login_at: string | null; created_at: string; password?: string;
}

function seedDirectory(): DirRow[] {
  const now = Date.now();
  const rows: DirRow[] = [
    { id: 1, name: 'Ana Gómez Rivera', email: 'ana@example.org', campus_id: 1, rank: 3, is_active: true, deleted: false, accepted: true, last_login_at: null, created_at: new Date(now - 90 * 86400_000).toISOString() },
    { id: 2, name: 'Luis Ortega Pérez', email: 'twofa@example.org', campus_id: 2, rank: 2, is_active: true, deleted: false, accepted: true, last_login_at: null, created_at: new Date(now - 80 * 86400_000).toISOString() },
    { id: 3, name: 'Sofía Super Admin', email: 'super@example.org', campus_id: null, rank: 4, is_active: true, deleted: false, accepted: true, last_login_at: null, created_at: new Date(now - 95 * 86400_000).toISOString() },
  ];
  const names = ['Elena', 'Jorge', 'Lucía', 'Pablo', 'Marta', 'Diego', 'Rosa', 'Iván', 'Carmen', 'Hugo'];
  const last = ['Salazar', 'Núñez', 'Cruz', 'Vega', 'Rojas'];
  for (let i = 0; i < 21; i++) {
    const id = 4 + i;
    rows.push({
      id, name: `${names[i % names.length]} ${last[i % last.length]} ${id}`, email: `persona${id}@example.org`,
      campus_id: (i % 3) + 1, rank: i === 5 ? 3 : 1, is_active: i % 6 !== 3, deleted: i === 9 || i === 15, accepted: i % 5 !== 4,
      last_login_at: i % 5 === 4 ? null : new Date(now - (i + 1) * 3 * 3600_000).toISOString(),
      created_at: new Date(now - (i + 2) * 86400_000).toISOString(),
    });
  }
  return rows;
}

const DIR_KEY = 'mock-api-directory';
function readDir(): DirRow[] {
  try {
    const raw = localStorage.getItem(DIR_KEY);
    if (raw) return JSON.parse(raw) as DirRow[];
  } catch { /* sin almacenamiento */ }
  return seedDirectory();
}
const writeDir = (d: DirRow[]) => { try { localStorage.setItem(DIR_KEY, JSON.stringify(d)); } catch { /* sin almacenamiento */ } };

const statusOf = (r: DirRow) => (r.deleted ? 'deleted' : !r.is_active ? 'inactive' : !r.accepted ? 'invited' : 'active');
const fold = (t: string) => t.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Reglas 1–8 de la spec 03, calculadas "en el servidor". */
function canFor(actor: MockUser, r: DirRow) {
  const a = RANK_BY_KEY[actor.level.key];
  const self = r.id === actor.id;
  const manage = a >= r.rank; // can_manage: nadie toca a quien tiene más nivel
  const f = (v: boolean) => manage && v;
  return {
    edit_name: f(a >= 2), edit_email_campus: f(a >= 3),
    deactivate: f(a >= 3 && !self && r.is_active && !r.deleted), reactivate: f(a >= 3 && !r.is_active && !r.deleted),
    resend_invitation: f(a >= 3 && !r.accepted && r.is_active && !r.deleted), send_password_reset: f(a >= 3 && r.accepted && r.is_active && !r.deleted),
    revoke_sessions: f(a >= 3 && !self && !r.deleted), delete: f(a >= 4 && !self && !r.deleted), restore: f(a >= 4 && r.deleted),
  };
}

function toRow(actor: MockUser, r: DirRow) {
  const campus = CAMPUSES.find((c) => c.id === r.campus_id) ?? null;
  return {
    id: r.id, name: r.name, email: r.email, is_active: r.is_active, status: statusOf(r), institution: { id: 1, short_name: 'Demo' },
    campus, last_login_at: r.last_login_at, created_at: r.created_at, can: canFor(actor, r),
  };
}

function usersApi(req: HttpRequest<unknown>, url: string, actor: MockUser): Observable<HttpEvent<unknown>> | null {
  const a = RANK_BY_KEY[actor.level.key];
  const dir = readDir();
  const inScope = (r: DirRow) => a >= 4 || r.campus_id === (actor.campus?.id ?? -1);
  const params = req.params;
  const b = (req.body ?? {}) as Record<string, unknown>;

  if (req.method === 'GET' && url === '/api/campuses/options') return ok(req, CAMPUSES.filter((c) => a >= 4 || c.id === actor.campus?.id));
  if (req.method === 'GET' && url === '/api/users') {
    const per = Number(params.get('per_page') ?? 5);
    const sort = params.get('sort');
    const status = params.get('filter[status]');
    if (![5, 10, 25, 50].includes(per) || (sort && !['name', 'email', 'created_at', 'last_login_at'].includes(sort)) || (status === 'deleted' && a < 4)) {
      return fail(req, 422, { message: 'Parámetros inválidos' });
    }
    let rows = dir.filter(inScope);
    if (status !== 'deleted') rows = rows.filter((r) => !r.deleted);
    if (status) rows = rows.filter((r) => statusOf(r) === status);
    const campus = params.get('filter[campus_id]');
    if (campus && a >= 4) rows = rows.filter((r) => String(r.campus_id) === campus);
    const q = fold(params.get('search') ?? '');
    if (q) rows = rows.filter((r) => fold(r.name).includes(q) || fold(r.email).includes(q));
    if (sort) {
      const k = sort as 'name' | 'email' | 'created_at' | 'last_login_at';
      const dirn = params.get('dir') === 'desc' ? -1 : 1;
      rows = [...rows].sort((x, y) => String(x[k] ?? '').localeCompare(String(y[k] ?? ''), 'es') * dirn);
    }
    const page = Math.max(1, Number(params.get('page') ?? 1));
    const last = Math.max(1, Math.ceil(rows.length / per));
    return ok(req, { data: rows.slice((page - 1) * per, page * per).map((r) => toRow(actor, r)), meta: { page, per_page: per, total: rows.length, last_page: last } });
  }
  if (req.method === 'POST' && url === '/api/users') {
    if (a < 2) return fail(req, 403, { message: 'Sin permiso' });
    const errors: Record<string, string[]> = {};
    const name = String(b['name'] ?? '').trim();
    const email = String(b['email'] ?? '').trim().toLowerCase();
    const campus = b['campus_id'] === null || b['campus_id'] === undefined ? null : Number(b['campus_id']);
    if (name.length < 2 || name.length > 120) errors['name'] = ['El nombre debe tener entre 2 y 120 caracteres.'];
    if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) errors['email'] = ['Escribe un correo válido.'];
    else if (dir.some((r) => !r.deleted && r.email.toLowerCase() === email)) errors['email'] = ['El correo ya está registrado.'];
    if (campus === null && a < 4) errors['campus_id'] = ['El plantel es obligatorio.'];
    if (Object.keys(errors).length) return fail(req, 422, { message: 'Datos inválidos', errors });
    if (campus !== null && a < 4 && campus !== actor.campus?.id) return fail(req, 404, { message: 'No encontrado' });
    const row: DirRow = { id: Math.max(...dir.map((r) => r.id)) + 1 + 99, name, email, campus_id: campus, rank: 1, is_active: true, deleted: false, accepted: false, last_login_at: null, created_at: new Date().toISOString() };
    writeDir([...dir, row]);
    return ok(req, { user: toRow(actor, row) }, 201);
  }

  const m = /^\/api\/users\/(\d+)(?:\/(\w[\w-]*))?$/.exec(url);
  if (!m) return null;
  const row = dir.find((r) => r.id === Number(m[1]));
  if (!row || !inScope(row)) return fail(req, 404, { message: 'No encontrado' });
  const sub = m[2];
  const can = canFor(actor, row);
  const save = (fn: (r: DirRow) => void) => { fn(row); writeDir(dir); };
  const denied = (flag: boolean) => (flag ? null : fail(req, 403, { code: 'insufficient_level', message: 'Nivel insuficiente' }));

  if (req.method === 'GET' && !sub) return ok(req, { user: toRow(actor, row) });
  if (req.method === 'PUT' && !sub) {
    const d = denied(can.edit_name);
    if (d) return d;
    const errors: Record<string, string[]> = {};
    const name = String(b['name'] ?? row.name).trim();
    if (name.length < 2 || name.length > 120) errors['name'] = ['El nombre debe tener entre 2 y 120 caracteres.'];
    let email = row.email;
    if (can.edit_email_campus && b['email'] !== undefined) {
      email = String(b['email']).trim().toLowerCase();
      if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) errors['email'] = ['Escribe un correo válido.'];
      else if (dir.some((r) => r.id !== row.id && !r.deleted && r.email.toLowerCase() === email)) errors['email'] = ['El correo ya está registrado.'];
    }
    if (Object.keys(errors).length) return fail(req, 422, { message: 'Datos inválidos', errors });
    save((r) => {
      r.name = name;
      r.email = email;
      if (can.edit_email_campus && 'campus_id' in b) r.campus_id = b['campus_id'] === null ? null : Number(b['campus_id']);
    });
    return ok(req, { user: toRow(actor, row) });
  }
  if (req.method === 'POST' && sub === 'deactivate') {
    const d = denied(can.deactivate);
    if (d) return d;
    save((r) => (r.is_active = false));
    return ok(req, { user: toRow(actor, row) });
  }
  if (req.method === 'POST' && sub === 'reactivate') {
    const d = denied(can.reactivate);
    if (d) return d;
    save((r) => (r.is_active = true));
    return ok(req, { user: toRow(actor, row) });
  }
  if (req.method === 'POST' && sub === 'invitation') {
    if (row.accepted) return fail(req, 409, { code: 'invitation_not_pending', message: 'La invitación ya no está pendiente.' });
    return denied(can.resend_invitation) ?? ok(req, null, 204);
  }
  if (req.method === 'POST' && sub === 'password-reset') {
    if (!row.accepted) return fail(req, 409, { code: 'invitation_pending', message: 'El usuario aún no acepta su invitación.' });
    return denied(can.send_password_reset) ?? ok(req, null, 204);
  }
  if (req.method === 'DELETE' && sub === 'sessions') return denied(can.revoke_sessions) ?? ok(req, null, 204);
  if (req.method === 'DELETE' && !sub) {
    const d = denied(can.delete);
    if (d) return d;
    save((r) => { r.deleted = true; r.is_active = false; });
    return ok(req, null, 204);
  }
  if (req.method === 'POST' && sub === 'restore') {
    const d = denied(can.restore);
    if (d) return d;
    save((r) => { r.deleted = false; r.is_active = false; });
    return ok(req, { user: toRow(actor, row) });
  }
  return null;
}

/** Usuario creado por invitación y ya activado (para poder iniciar sesión en el mock). */
function dirUser(email: string, id?: number): MockUser | null {
  const r = readDir().find((x) => x.id >= 100 && x.accepted && x.is_active && !x.deleted && (id ? x.id === id : x.email === email));
  if (!r) return null;
  const campus = CAMPUSES.find((c) => c.id === r.campus_id);
  return { id: r.id, name: r.name, email: r.email, level: LEVEL_BY_RANK[r.rank], campus: campus ? { id: campus.id, name: campus.name } : null, tfRequired: false };
}

function handle(req: HttpRequest<unknown>): Observable<HttpEvent<unknown>> {
  const url = new URL(req.url, location.origin).pathname;
  const key = `${req.method} ${url}`;
  const st = readState();
  const user = currentUser();
  const mutating = req.method !== 'GET';

  if (mutating && !req.headers.get('X-XSRF-TOKEN')) return fail(req, 419, { message: 'CSRF token mismatch.' });
  if (!req.headers.get('X-Requested-With')) return fail(req, 400, { message: 'Falta X-Requested-With' });

  switch (key) {
    case 'GET /sanctum/csrf-cookie':
      setCookie('XSRF-TOKEN', 'mock-csrf-token');
      return ok(req, null, 204);
    case 'GET /api/auth/config':
      return ok(req, { captcha: { driver: 'none', site_key: null }, password_min: 12, branding: null });
    case 'POST /api/auth/login': {
      const b = body(req);
      const emailIn = (b['email'] ?? '').trim().toLowerCase();
      const u = USERS.find((x) => x.email === emailIn) ?? dirUser(emailIn);
      const pw = u ? (st.passwords[u.id] ?? (u.id >= 100 ? readDir().find((r) => r.id === u.id)?.password : PASSWORD)) : null;
      if (!u || b['password'] !== pw) return generic(req);
      if (st.tf[u.id]) {
        setCookie(CHALLENGE_COOKIE, `${u.id}:${Date.now() + 5 * 60_000}`);
        return ok(req, { two_factor_required: true });
      }
      setCookie(SESSION_COOKIE, String(u.id));
      return ok(req, { two_factor_required: false, user: { id: u.id, name: u.name, email: u.email } });
    }
    case 'POST /api/auth/two-factor-challenge': {
      const [id, exp] = (cookie(CHALLENGE_COOKIE) ?? '').split(':').map(Number);
      const u = USERS.find((x) => x.id === id);
      if (!u || Date.now() > exp) {
        delCookie(CHALLENGE_COOKIE);
        return fail(req, 410, { code: 'challenge_expired', message: 'El desafío expiró' });
      }
      const b = body(req);
      if (b['code'] !== TOTP_CODE && b['recovery_code'] !== RECOVERY) return fail(req, 422, { message: 'Código inválido' });
      delCookie(CHALLENGE_COOKIE);
      setCookie(SESSION_COOKIE, String(u.id));
      return ok(req, { user: { id: u.id, name: u.name, email: u.email } });
    }
    case 'POST /api/auth/logout':
      delCookie(SESSION_COOKIE);
      return ok(req, null, 204);
    case 'POST /api/auth/accept-invitation': {
      const b = body(req);
      const d = readDir();
      const r = d.find((x) => x.email.toLowerCase() === (b['email'] ?? '').toLowerCase() && !x.accepted && x.is_active && !x.deleted);
      if (!r || b['token'] !== 'valid-invite' || !b['password'] || b['password'] !== b['password_confirmation']) {
        return fail(req, 422, { message: 'Invitación inválida o vencida' });
      }
      r.accepted = true;
      r.password = b['password'];
      writeDir(d);
      return ok(req, { message: 'Tu contraseña fue creada. Inicia sesión.' });
    }
    case 'POST /api/auth/forgot-password':
      return ok(req, { message: 'Si el correo está registrado, recibirás un enlace para restablecer tu contraseña.' });
    case 'POST /api/auth/reset-password': {
      const b = body(req);
      const u = USERS.find((x) => x.email === b['email']);
      if (!u || b['token'] !== 'valid-token' || !b['password'] || b['password'] !== b['password_confirmation']) {
        return fail(req, 422, { message: 'Enlace inválido o vencido' });
      }
      st.passwords[u.id] = b['password'];
      writeState(st);
      return ok(req, { message: 'Tu contraseña fue restablecida. Inicia sesión.' });
    }
  }

  // --- A partir de aquí se requiere sesión ---
  if (!user) return fail(req, 401, { message: 'No autenticado' });
  const usersRes = usersApi(req, url, user);
  if (usersRes) return usersRes;

  switch (key) {
    case 'GET /api/auth/verify':
      return ok(req, null, 204);
    case 'GET /api/me':
      return ok(req, me(user, st));
    case 'GET /api/me/menus':
      return ok(req, MENUS);
    case 'PUT /api/me/password': {
      const b = body(req);
      if (b['current_password'] !== (st.passwords[user.id] ?? PASSWORD) || b['password'] !== b['password_confirmation'] || (b['password'] ?? '').length < 12) {
        return fail(req, 422, { message: 'La contraseña actual no es correcta o la nueva no cumple la política.' });
      }
      st.passwords[user.id] = b['password'];
      writeState(st);
      return ok(req, null, 204);
    }
    case 'POST /api/me/confirm-password':
      if (body(req)['password'] !== (st.passwords[user.id] ?? PASSWORD)) return fail(req, 422, { message: 'Contraseña incorrecta' });
      st.confirmedAt = Date.now();
      writeState(st);
      return ok(req, null, 204);
    case 'POST /api/me/two-factor/enable':
      if (Date.now() - st.confirmedAt > 15 * 60_000) return fail(req, 423, { code: 'password_confirmation_required', message: 'Confirma tu contraseña' });
      st.pendingSecret = true;
      writeState(st);
      return ok(req, { qr_svg: QR, secret: 'JBSWY3DPEHPK3PXP' });
    case 'POST /api/me/two-factor/confirm':
      if (!st.pendingSecret || body(req)['code'] !== TOTP_CODE) return fail(req, 422, { message: 'Código inválido' });
      st.tf[user.id] = true;
      st.pendingSecret = false;
      writeState(st);
      return ok(req, { recovery_codes: newCodes() });
    case 'POST /api/me/two-factor/recovery-codes': {
      const b = body(req);
      if (b['password'] !== (st.passwords[user.id] ?? PASSWORD) || b['code'] !== TOTP_CODE) return fail(req, 422, { message: 'Contraseña o código inválido' });
      return ok(req, { recovery_codes: newCodes() });
    }
    case 'DELETE /api/me/two-factor': {
      const b = body(req);
      if (b['password'] !== (st.passwords[user.id] ?? PASSWORD) || b['code'] !== TOTP_CODE) return fail(req, 422, { message: 'Contraseña o código inválido' });
      st.tf[user.id] = false;
      writeState(st);
      return ok(req, null, 204);
    }
    case 'GET /api/me/preferences': {
      // "Servidor": cookie propia, para que sobreviva a borrar localStorage (como en el backend real).
      const raw = cookie(`mock_prefs_${user.id}`);
      return ok(req, raw ? JSON.parse(raw) : { preferences: {}, updated_at: null });
    }
    case 'PUT /api/me/preferences': {
      const updated_at = new Date().toISOString();
      setCookie(`mock_prefs_${user.id}`, JSON.stringify({ preferences: (req.body as { preferences: unknown }).preferences, updated_at }));
      return ok(req, { updated_at });
    }
    case 'GET /api/me/sessions': {
      const list = [{ id: 'cur', ip: '127.0.0.1', browser: 'Chrome en Linux', last_activity: new Date(Date.now() - 20_000).toISOString(), is_current: true }];
      if (st.otherSessions) list.push({ id: 'other-1', ip: '10.0.0.8', browser: 'Firefox en Windows', last_activity: new Date(Date.now() - 2 * 3600_000).toISOString(), is_current: false });
      return ok(req, list);
    }
    case 'DELETE /api/me/sessions':
      if (body(req)['password'] !== (st.passwords[user.id] ?? PASSWORD)) return fail(req, 422, { message: 'Contraseña incorrecta' });
      st.otherSessions = false;
      writeState(st);
      return ok(req, null, 204);
  }
  if (req.method === 'GET' && url.startsWith('/api/audit/')) {
    const page = Number(req.params.get('page') ?? 1);
    const per = 10;
    const all = Array.from({ length: 23 }, (_, i) => ({
      id: 100 - i, action: i === 22 ? 'created' : 'updated',
      changes: i === 22 ? null : { name: ['Nombre anterior ' + i, 'Nombre nuevo ' + i], is_active: [true, false] },
      actor: i % 5 === 4 ? null : { id: 1, name: 'Ana Gómez Rivera' },
      created_at: new Date(Date.now() - (i + 1) * 3600_000).toISOString(),
    }));
    return ok(req, { data: all.slice((page - 1) * per, page * per), meta: { page, per_page: per, total: all.length, last_page: Math.ceil(all.length / per) } });
  }
  if (req.method === 'DELETE' && url.startsWith('/api/me/sessions/')) {
    st.otherSessions = false;
    writeState(st);
    return ok(req, null, 204);
  }
  return fail(req, 404, { message: 'No encontrado (mock)' });
}

export const mockApiInterceptor: HttpInterceptorFn = (req, next) => {
  if (!/^(\/api\/|\/sanctum\/)/.test(new URL(req.url, location.origin).pathname)) return next(req);
  return of(null).pipe(delay(120), mergeMap(() => handle(req)));
};
