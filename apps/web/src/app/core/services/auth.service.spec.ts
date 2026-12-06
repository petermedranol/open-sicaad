import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { Injector, runInInjectionContext } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { AuthService, RELOAD_APP } from './auth.service';
import { AuthSyncService } from './auth-sync.service';
import { PreferencesService } from './preferences.service';
import { ToastService } from './toast.service';
import { MeResponse } from '../models/api';

const wait = (ms = 30) => new Promise((r) => setTimeout(r, ms));
const meOf = (id: number): MeResponse => ({
  user: { id, name: 'Ana', email: 'ana@example.org' },
  max_level: { key: 'administrator', name: 'Administrador' },
  institution: null,
  campus: null,
  two_factor: { enabled: false, required: false, satisfied: false },
});

function setup() {
  const reload = vi.fn();
  TestBed.configureTestingModule({
    providers: [provideHttpClient(), provideHttpClientTesting(), provideRouter([]), { provide: RELOAD_APP, useValue: () => reload() }],
  });
  const http = TestBed.inject(HttpTestingController);
  const auth = TestBed.inject(AuthService);
  const router = TestBed.inject(Router);
  const nav = vi.spyOn(router, 'navigate').mockResolvedValue(true);
  const navUrl = vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
  return { http, auth, router, nav, navUrl, reload };
}

/** Tras /api/me el servicio hidrata preferencias (GET /api/me/preferences). */
async function flushMe(http: HttpTestingController, me: MeResponse) {
  http.expectOne('/api/me').flush(me);
  await wait(0);
  http.expectOne('/api/me/preferences').flush({ preferences: {}, updated_at: null });
}

async function flushCsrf(http: HttpTestingController) {
  await wait(0);
  http.expectOne('/sanctum/csrf-cookie').flush('', { status: 204, statusText: 'No Content' });
}

describe('AuthService', () => {
  it('login sin 2FA: csrf, POST y carga de /api/me', async () => {
    const { http, auth } = setup();
    const p = auth.login('ana@example.org', 'secreto');
    await flushCsrf(http);
    await wait(0);
    const req = http.expectOne('/api/auth/login');
    expect(req.request.method).toBe('POST');
    expect(req.request.body).toEqual({ email: 'ana@example.org', password: 'secreto' });
    expect(req.request.withCredentials).toBe(false); // lo añade el interceptor (no registrado aquí)
    req.flush({ two_factor_required: false, user: { id: 1, name: 'Ana', email: 'ana@example.org' } });
    await wait(0);
    await flushMe(http, meOf(1));
    const res = await p;
    expect(res.two_factor_required).toBe(false);
    expect(auth.user()?.id).toBe(1);
    expect(auth.challengePending()).toBe(false);
  });

  it('login con 2FA: queda desafío pendiente y no hay usuario aún', async () => {
    const { http, auth } = setup();
    const p = auth.login('ana@example.org', 'secreto');
    await flushCsrf(http);
    await wait(0);
    http.expectOne('/api/auth/login').flush({ two_factor_required: true });
    const res = await p;
    expect(res.two_factor_required).toBe(true);
    expect(auth.challengePending()).toBe(true);
    expect(auth.user()).toBeNull();
    http.expectNone('/api/me');
  });

  it('desafío 2FA correcto autentica', async () => {
    const { http, auth } = setup();
    auth.challengePending.set(true);
    const p = auth.submitChallenge({ code: '123456' });
    await flushCsrf(http);
    await wait(0);
    const req = http.expectOne('/api/auth/two-factor-challenge');
    expect(req.request.body).toEqual({ code: '123456' });
    req.flush({ user: { id: 1, name: 'Ana', email: 'ana@example.org' } });
    await wait(0);
    await flushMe(http, meOf(1));
    await p;
    expect(auth.user()?.id).toBe(1);
    expect(auth.challengePending()).toBe(false);
  });

  it('logout: POST, limpia estado y navega a /login', async () => {
    const { http, auth, nav } = setup();
    auth.me.set(meOf(1));
    auth.menus.set([{ key: 'a', label: 'A', icon: null, route: '/', level: null, is_self: false, children: [] }]);
    const p = auth.logout();
    await flushCsrf(http);
    await wait(0);
    http.expectOne('/api/auth/logout').flush(null, { status: 204, statusText: 'No Content' });
    await p;
    expect(auth.user()).toBeNull();
    expect(auth.menus()).toEqual([]);
    expect(nav).toHaveBeenCalledWith(['/login']);
  });

  it('sincronización: logout en la pestaña A limpia y navega en B', async () => {
    const { http, auth, nav } = setup();
    // Pestaña A: segunda instancia del servicio de canal; AuthService es la pestaña B.
    auth.me.set(meOf(1));
    auth.loaded.set(true);
    const syncA = runInInjectionContext(TestBed.inject(Injector), () => new AuthSyncService());
    syncA.emit('logged_out', 1);
    await wait(); // B recibe y re-verifica con /api/me
    http.expectOne('/api/me').flush({ message: 'No autenticado' }, { status: 401, statusText: 'Unauthorized' });
    await wait();
    expect(auth.user()).toBeNull();
    expect(nav).toHaveBeenCalledWith(['/login']);
    expect(TestBed.inject(ToastService).toasts().some((t) => t.text === 'Tu sesión se cerró en otra pestaña')).toBe(true);
  });

  it('sincronización: mensaje con otro userId provoca recarga completa', async () => {
    const { http, auth, reload } = setup();
    auth.me.set(meOf(1));
    auth.loaded.set(true);
    const p = auth.handleRemoteEvent({ type: 'logged_in', userId: 2, at: Date.now() });
    await wait(0);
    await flushMe(http, meOf(2));
    await p;
    expect(reload).toHaveBeenCalledOnce();
    expect(auth.user()).toBeNull(); // estado limpiado antes de recargar
  });

  it('sincronización: logged_in estando en /login va al dashboard', async () => {
    const { http, auth, router, navUrl } = setup();
    vi.spyOn(router, 'url', 'get').mockReturnValue('/login');
    auth.loaded.set(true);
    const p = auth.handleRemoteEvent({ type: 'logged_in', userId: 1, at: Date.now() });
    await wait(0);
    await flushMe(http, meOf(1));
    await p;
    expect(navUrl).toHaveBeenCalledWith('/');
  });

  it('logout: el PUT de preferencias va ANTES del POST de logout', async () => {
    const { http, auth } = setup();
    const prefs = TestBed.inject(PreferencesService);
    const p0 = auth.loadMe();
    await wait(0);
    await flushMe(http, meOf(1));
    await p0;
    const order: string[] = [];
    const p = auth.logout();
    await wait(0);
    const put = http.expectOne('/api/me/preferences');
    expect(put.request.method).toBe('PUT');
    order.push('put');
    put.flush({ updated_at: '2026-12-06T00:00:00Z' });
    await flushCsrf(http);
    await wait(0);
    http.expectNone('/api/auth/logout-never');
    const post = http.expectOne('/api/auth/logout');
    order.push('post');
    post.flush(null, { status: 204, statusText: 'No Content' });
    expect(await p).toBe(true);
    expect(order).toEqual(['put', 'post']);
    expect(prefs).toBeTruthy();
  });

  it('logout: si el PUT de preferencias falla igual se cierra sesión', async () => {
    const { http, auth } = setup();
    const p0 = auth.loadMe();
    await wait(0);
    await flushMe(http, meOf(1));
    await p0;
    const p = auth.logout();
    await wait(0);
    http.expectOne('/api/me/preferences').flush({}, { status: 500, statusText: 'err' });
    await flushCsrf(http);
    await wait(0);
    http.expectOne('/api/auth/logout').flush(null, { status: 204, statusText: 'No Content' });
    expect(await p).toBe(true);
    expect(auth.user()).toBeNull();
  });

  it('logout fallido (500): toast de error, la sesión sigue y no se avisa a otras pestañas', async () => {
    const { http, auth, nav } = setup();
    auth.me.set(meOf(1));
    const spy = new BroadcastChannel('open-sicaad-auth');
    const got: unknown[] = [];
    spy.onmessage = (e) => got.push(e.data);
    const p = auth.logout();
    await flushCsrf(http);
    await wait(0);
    http.expectOne('/api/auth/logout').flush({}, { status: 500, statusText: 'err' });
    expect(await p).toBe(false);
    await wait();
    spy.close();
    expect(auth.user()?.id).toBe(1);
    expect(got).toEqual([]);
    expect(nav).not.toHaveBeenCalled();
    expect(TestBed.inject(ToastService).toasts().some((t) => t.kind === 'error')).toBe(true);
  });

  it('carrera: un /api/me iniciado antes del logout se descarta al llegar después', async () => {
    const { http, auth } = setup();
    auth.me.set(meOf(1));
    auth.loaded.set(false);
    const stale = auth.loadMe(); // en vuelo
    await wait(0);
    const staleReq = http.expectOne('/api/me');
    const out = auth.logout();
    await flushCsrf(http);
    await wait(0);
    http.expectOne('/api/auth/logout').flush(null, { status: 204, statusText: 'No Content' });
    await out;
    staleReq.flush(meOf(1)); // respuesta tardía de la sesión anterior
    await stale;
    await wait();
    http.expectNone('/api/me/preferences');
    expect(auth.user()).toBeNull();
  });
});
