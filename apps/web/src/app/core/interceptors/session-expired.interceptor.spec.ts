import { HttpClient, provideHttpClient, withInterceptors } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { MeResponse } from '../models/api';
import { AuthService } from '../services/auth.service';
import { AUTH_CHANNEL } from '../services/auth-sync.service';
import { credentialsInterceptor } from './credentials.interceptor';
import { sessionExpiredInterceptor } from './session-expired.interceptor';

const wait = (ms = 30) => new Promise((r) => setTimeout(r, ms));
const me = { user: { id: 1, name: 'A', email: 'a@b.c' }, max_level: null, institution: null, campus: null, two_factor: { enabled: false, required: false, satisfied: false } } as MeResponse;

function setup() {
  TestBed.configureTestingModule({
    providers: [provideHttpClient(withInterceptors([credentialsInterceptor, sessionExpiredInterceptor])), provideHttpClientTesting(), provideRouter([])],
  });
  const router = TestBed.inject(Router);
  vi.spyOn(router, 'url', 'get').mockReturnValue('/settings/security');
  const nav = vi.spyOn(router, 'navigate').mockResolvedValue(true);
  return { http: TestBed.inject(HttpClient), ctl: TestBed.inject(HttpTestingController), auth: TestBed.inject(AuthService), nav };
}

describe('interceptores', () => {
  it('credentials: withCredentials y X-Requested-With', () => {
    const { http, ctl } = setup();
    http.get('/api/me/menus').subscribe();
    const r = ctl.expectOne('/api/me/menus');
    expect(r.request.withCredentials).toBe(true);
    expect(r.request.headers.get('X-Requested-With')).toBe('XMLHttpRequest');
  });

  it('401 con sesión: limpia, avisa por el canal y va a /login con returnUrl', async () => {
    const { http, ctl, auth, nav } = setup();
    auth.me.set(me);
    const spy = new BroadcastChannel(AUTH_CHANNEL);
    const received: { type: string }[] = [];
    spy.onmessage = (e) => received.push(e.data);
    http.get('/api/me/sessions').subscribe({ error: () => undefined });
    ctl.expectOne('/api/me/sessions').flush({}, { status: 401, statusText: 'Unauthorized' });
    await wait();
    spy.close();
    expect(auth.user()).toBeNull();
    expect(nav).toHaveBeenCalledWith(['/login'], { queryParams: { returnUrl: '/settings/security' } });
    expect(received.map((m) => m.type)).toEqual(['session_expired']);
  });

  it('419 con sesión también expira', () => {
    const { http, ctl, auth, nav } = setup();
    auth.me.set(me);
    http.post('/api/me/password', {}).subscribe({ error: () => undefined });
    ctl.expectOne('/api/me/password').flush({}, { status: 419, statusText: 'Page Expired' });
    expect(nav).toHaveBeenCalled();
  });

  it('401 del login (sin sesión) no redirige: lo maneja la pantalla', () => {
    const { http, ctl, nav } = setup();
    http.post('/api/auth/login', {}).subscribe({ error: () => undefined });
    ctl.expectOne('/api/auth/login').flush({}, { status: 401, statusText: 'Unauthorized' });
    expect(nav).not.toHaveBeenCalled();
  });
});
