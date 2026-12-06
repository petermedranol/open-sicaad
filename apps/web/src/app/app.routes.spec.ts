import { routes } from './app.routes';

describe('rutas', () => {
  it('/reset-password no usa guestGuard (el enlace funciona con sesión abierta)', () => {
    const reset = routes.find((r) => r.path === 'reset-password');
    expect(reset).toBeDefined();
    expect(reset?.canActivate).toBeUndefined();
    expect(reset?.children?.every((c) => !c.canActivate)).toBe(true);
    // y no cuelga de ningún grupo protegido por guestGuard
    const guarded = routes.filter((r) => r.canActivate?.length && r.children?.some((c) => c.path === 'reset-password'));
    expect(guarded).toEqual([]);
  });

  it('login sí está tras guestGuard', () => {
    const g = routes.find((r) => r.children?.some((c) => c.path === 'login'));
    expect(g?.canActivate?.length).toBe(1);
  });
});
