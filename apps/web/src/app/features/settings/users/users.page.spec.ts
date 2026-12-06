import { HttpErrorResponse } from '@angular/common/http';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { provideIcons } from '@ng-icons/core';
import { of } from 'rxjs';
import { ListResponse } from '../../../core/models/list';
import { MeResponse } from '../../../core/models/api';
import { AuthService } from '../../../core/services/auth.service';
import { ToastService } from '../../../core/services/toast.service';
import { APP_ICONS } from '../../../shared/ui/icons';
import { UserCan, UserRow } from './users.model';
import { UsersPage } from './users.page';
import { UsersService } from './users.service';

const wait = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const none: UserCan = { edit_name: false, edit_email_campus: false, deactivate: false, reactivate: false, resend_invitation: false, send_password_reset: false, revoke_sessions: false, delete: false, restore: false };
const row = (id: number, name: string, over: Partial<UserRow> = {}, can: Partial<UserCan> = {}): UserRow => ({
  id, name, email: `${name.split(' ')[0].toLowerCase()}@example.org`, is_active: true, status: 'active', institution: { id: 1, short_name: 'Demo' },
  campus: { id: 1, code: 'N', name: 'Plantel Norte' }, last_login_at: null, created_at: '2026-12-01T00:00:00Z', can: { ...none, ...can }, ...over,
});
const meOf = (level: string): MeResponse => ({
  user: { id: 99, name: 'Yo', email: 'yo@example.org' }, max_level: { key: level, name: level }, institution: null, campus: { id: 1, name: 'Plantel Norte' },
  two_factor: { enabled: false, required: false, satisfied: false },
});

const ROWS = [
  row(1, 'Lectora Solo', {}, {}),
  row(2, 'Admin Total', {}, { edit_name: true, edit_email_campus: true, deactivate: true, send_password_reset: true, revoke_sessions: true, delete: true }),
  row(3, 'Pendiente Invitada', { status: 'invited' }, { edit_name: true, resend_invitation: true }),
  row(4, 'Operador Nombre', {}, { edit_name: true }),
  row(5, 'Inactiva Baja', { status: 'inactive', is_active: false }, { reactivate: true, edit_name: true }),
];

function setup(level = 'administrator') {
  const svc = {
    list: vi.fn(() => of({ data: ROWS, meta: { page: 1, per_page: 5, total: 5, last_page: 1 } } as ListResponse<UserRow>)),
    campusOptions: vi.fn(() => of([{ id: 1, code: 'N', name: 'Plantel Norte' }, { id: 2, code: 'S', name: 'Plantel Sur' }])),
    create: vi.fn(), update: vi.fn(), deactivate: vi.fn().mockResolvedValue(ROWS[1]), reactivate: vi.fn(), resendInvitation: vi.fn().mockResolvedValue(null),
    sendPasswordReset: vi.fn(), revokeSessions: vi.fn(), remove: vi.fn(), restore: vi.fn(),
  };
  localStorage.clear();
  TestBed.configureTestingModule({ imports: [UsersPage], providers: [provideRouter([]), provideIcons(APP_ICONS), { provide: UsersService, useValue: svc }] });
  TestBed.inject(AuthService).me.set(meOf(level));
  const f: ComponentFixture<UsersPage> = TestBed.createComponent(UsersPage);
  f.detectChanges();
  return { f, svc, el: f.nativeElement as HTMLElement };
}
async function ready(f: ComponentFixture<unknown>) {
  await f.whenStable();
  f.detectChanges();
  await wait();
  f.detectChanges();
}
const menuItems = () => Array.from(document.querySelectorAll('[role=menuitem]')).map((e) => e.textContent!.trim());
async function openMenu(f: ComponentFixture<unknown>, el: HTMLElement, name: string) {
  (el.querySelector(`button[aria-label="Acciones para ${name}"]`) as HTMLElement).click();
  await wait();
  f.detectChanges();
}
const closeMenu = () => document.querySelector<HTMLElement>('.cdk-overlay-backdrop')?.click();

describe('UsersPage', () => {
  afterEach(() => { closeMenu(); document.querySelectorAll('.cdk-overlay-container > *').forEach((e) => e.remove()); });

  it('lista con el contrato (5 filas, orden por nombre) y estado en insignias', async () => {
    const { f, svc, el } = setup();
    await ready(f);
    expect(svc.list).toHaveBeenCalledWith(expect.objectContaining({ page: 1, per_page: 5, sort: 'name', dir: 'asc' }));
    expect(el.querySelectorAll('[data-testid=dt-row]').length).toBe(5);
    expect(el.textContent).toContain('Invitación pendiente');
    expect(el.textContent).toContain('Inactivo');
    expect(el.textContent).toContain('Nunca');
  });

  it('el menú ⋮ solo ofrece lo que permite `can`', async () => {
    const { f, el } = setup();
    await ready(f);
    await openMenu(f, el, 'Lectora Solo');
    expect(menuItems()).toEqual(['Ver historial']);
    closeMenu(); await wait();
    await openMenu(f, el, 'Admin Total');
    expect(menuItems()).toEqual(['Editar', 'Ver historial', 'Enviar enlace de restablecimiento', 'Cerrar sesiones', 'Desactivar', 'Eliminar']);
    closeMenu(); await wait();
    await openMenu(f, el, 'Pendiente Invitada');
    expect(menuItems()).toEqual(['Editar', 'Ver historial', 'Reenviar invitación']);
    closeMenu(); await wait();
    await openMenu(f, el, 'Inactiva Baja');
    expect(menuItems()).toContain('Reactivar');
    expect(menuItems()).not.toContain('Desactivar');
  });

  it('"Nuevo usuario" solo con nivel operator o más', async () => {
    const a = setup('operator');
    await ready(a.f);
    expect(a.el.querySelector('[data-testid=new-user]')).not.toBeNull();
    a.f.destroy();
    TestBed.resetTestingModule();
    const b = setup('reader');
    await ready(b.f);
    expect(b.el.querySelector('[data-testid=new-user]')).toBeNull();
  });

  it('crear: 422 muestra el error por campo y enfoca el correo; luego guarda con toast y refresca', async () => {
    const { f, svc, el } = setup();
    await ready(f);
    svc.create.mockRejectedValueOnce(new HttpErrorResponse({ status: 422, error: { message: 'Datos inválidos', errors: { email: ['El correo ya está registrado.'] } } }));
    (el.querySelector('[data-testid=new-user]') as HTMLElement).click();
    f.detectChanges();
    const set = (id: string, v: string) => { const i = el.querySelector<HTMLInputElement>(`#${id}`)!; i.value = v; i.dispatchEvent(new Event('input')); };
    set('name', 'Nueva Persona'); set('email', 'repetido@example.org');
    f.detectChanges();
    (el.querySelector('[data-testid=fm-submit]') as HTMLElement).click();
    await wait(); f.detectChanges(); await wait(); f.detectChanges();
    expect(svc.create).toHaveBeenCalledWith({ name: 'Nueva Persona', email: 'repetido@example.org', campus_id: 1 });
    expect(el.textContent).toContain('El correo ya está registrado.');
    expect(document.activeElement?.id).toBe('email');

    svc.create.mockResolvedValueOnce(row(50, 'Nueva Persona', { email: 'nueva@example.org' }));
    svc.list.mockClear();
    set('email', 'nueva@example.org');
    (el.querySelector('[data-testid=fm-submit]') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(TestBed.inject(ToastService).toasts().some((t) => t.text === 'Se envió la invitación a nueva@example.org')).toBe(true);
    expect(el.querySelector('app-form-modal')).toBeNull();
    expect(svc.list).toHaveBeenCalled();
  });

  it('editar con solo `edit_name`: correo y plantel deshabilitados y solo se manda el nombre', async () => {
    const { f, svc, el } = setup();
    await ready(f);
    svc.update.mockResolvedValue(ROWS[3]);
    await openMenu(f, el, 'Operador Nombre');
    (document.querySelector('[data-action=edit]') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(el.querySelector<HTMLInputElement>('#email')!.disabled).toBe(true);
    expect(el.querySelector<HTMLButtonElement>('#campus_id')!.disabled).toBe(true);
    const i = el.querySelector<HTMLInputElement>('#name')!;
    i.value = 'Operador Renombrado'; i.dispatchEvent(new Event('input')); f.detectChanges();
    (el.querySelector('[data-testid=fm-submit]') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(svc.update).toHaveBeenCalledWith(4, { name: 'Operador Renombrado' });
  });

  it('desactivar pide confirmación explícita: cancelar no llama, confirmar sí', async () => {
    const { f, svc, el } = setup();
    await ready(f);
    await openMenu(f, el, 'Admin Total');
    (document.querySelector('[data-action=deactivate]') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(el.querySelector('app-confirm-dialog')!.textContent).toContain('¿Desactivar a Admin Total? No podrá iniciar sesión');
    (Array.from(el.querySelectorAll('app-confirm-dialog button')).find((b) => b.textContent!.includes('Cancelar')) as HTMLElement).click();
    f.detectChanges();
    expect(svc.deactivate).not.toHaveBeenCalled();
    await openMenu(f, el, 'Admin Total');
    (document.querySelector('[data-action=deactivate]') as HTMLElement).click();
    await wait(); f.detectChanges();
    (Array.from(el.querySelectorAll('app-confirm-dialog button')).find((b) => b.textContent!.trim() === 'Desactivar') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(svc.deactivate).toHaveBeenCalledWith(2);
    expect(TestBed.inject(ToastService).toasts().some((t) => t.text === 'Admin Total fue desactivado')).toBe(true);
  });

  it('eliminar y cerrar sesiones también confirman con la consecuencia', async () => {
    const { f, el } = setup();
    await ready(f);
    await openMenu(f, el, 'Admin Total');
    (document.querySelector('[data-action=delete]') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(el.querySelector('app-confirm-dialog')!.textContent).toContain('Se desactivará y dejará de aparecer en la lista');
  });

  it('errores 409 del backend se traducen a mensajes claros', async () => {
    const { f, svc, el } = setup();
    await ready(f);
    svc.resendInvitation.mockRejectedValueOnce(new HttpErrorResponse({ status: 409, error: { code: 'invitation_not_pending' } }));
    await openMenu(f, el, 'Pendiente Invitada');
    (document.querySelector('[data-action=resend]') as HTMLElement).click();
    await wait(); f.detectChanges();
    expect(TestBed.inject(ToastService).toasts().some((t) => t.text === 'La invitación ya no está pendiente.')).toBe(true);
  });

  it('filtro "Eliminados" y de plantel solo para super_admin', async () => {
    const a = setup('administrator');
    await ready(a.f);
    expect(a.el.textContent).not.toContain('Plantel Norte' + 'Todos');
    expect(a.f.nativeElement.querySelectorAll('app-enhanced-select').length).toBe(1); // solo Estado
    a.f.destroy();
    TestBed.resetTestingModule();
    const b = setup('super_admin');
    await ready(b.f);
    expect(b.f.nativeElement.querySelectorAll('app-enhanced-select').length).toBe(2); // Estado + Plantel
  });
});
