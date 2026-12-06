import { TestBed } from '@angular/core/testing';
import { ActivatedRouteSnapshot, Router, RouterStateSnapshot, UrlTree, convertToParamMap, provideRouter } from '@angular/router';
import { MeResponse } from '../models/api';
import { AuthService } from '../services/auth.service';
import { authGuard } from './auth.guard';
import { challengeGuard } from './challenge.guard';
import { guestGuard } from './guest.guard';
import { twoFactorEnrollmentGuard } from './two-factor-enrollment.guard';

const me = (tf = { enabled: false, required: false, satisfied: false }): MeResponse => ({
  user: { id: 1, name: 'Ana', email: 'a@b.c' }, max_level: null, institution: null, campus: null, two_factor: tf,
});
const state = (url: string) => ({ url }) as RouterStateSnapshot;
const route = (q: Record<string, string> = {}) => ({ queryParamMap: convertToParamMap(q) }) as unknown as ActivatedRouteSnapshot;

function setup(result: MeResponse | null) {
  TestBed.configureTestingModule({ providers: [provideRouter([])] });
  const auth = TestBed.inject(AuthService);
  vi.spyOn(auth, 'ensureLoaded').mockResolvedValue(result);
  return { auth, router: TestBed.inject(Router) };
}
const run = <T>(fn: () => T) => TestBed.runInInjectionContext(fn);

describe('guards', () => {
  it('authGuard: sin sesión redirige a /login con returnUrl', async () => {
    const { router } = setup(null);
    const r = (await run(() => authGuard(route(), state('/settings/security')))) as UrlTree;
    expect(router.serializeUrl(r)).toBe('/login?returnUrl=%2Fsettings%2Fsecurity');
  });

  it('authGuard: con sesión deja pasar', async () => {
    setup(me());
    expect(await run(() => authGuard(route(), state('/')))).toBe(true);
  });

  it('guestGuard: con sesión manda al dashboard o a returnUrl seguro', async () => {
    const { router } = setup(me());
    expect(router.serializeUrl((await run(() => guestGuard(route(), state('/login')))) as UrlTree)).toBe('/');
    expect(router.serializeUrl((await run(() => guestGuard(route({ returnUrl: '/settings/security' }), state('/login')))) as UrlTree)).toBe('/settings/security');
    expect(router.serializeUrl((await run(() => guestGuard(route({ returnUrl: '//evil.com' }), state('/login')))) as UrlTree)).toBe('/');
  });

  it('guestGuard: sin sesión deja ver /login', async () => {
    setup(null);
    expect(await run(() => guestGuard(route(), state('/login')))).toBe(true);
  });

  it('twoFactorEnrollmentGuard: 2FA requerido sin enrolar redirige a Seguridad; en Seguridad deja pasar', async () => {
    const { router } = setup(me({ enabled: false, required: true, satisfied: false }));
    const r = (await run(() => twoFactorEnrollmentGuard(route(), state('/')))) as UrlTree;
    expect(router.serializeUrl(r)).toBe('/settings/security?enroll=1');
    expect(await run(() => twoFactorEnrollmentGuard(route(), state('/settings/security?enroll=1')))).toBe(true);
  });

  it('twoFactorEnrollmentGuard: sin requerimiento o ya satisfecho pasa', async () => {
    setup(me({ enabled: true, required: true, satisfied: true }));
    expect(await run(() => twoFactorEnrollmentGuard(route(), state('/')))).toBe(true);
  });

  it('challengeGuard: solo con desafío pendiente', () => {
    const { auth, router } = setup(null);
    expect(router.serializeUrl(run(() => challengeGuard(route(), state('/two-factor-challenge'))) as UrlTree)).toBe('/login');
    auth.challengePending.set(true);
    expect(run(() => challengeGuard(route(), state('/two-factor-challenge')))).toBe(true);
  });
});
