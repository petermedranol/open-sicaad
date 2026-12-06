import { ResetParamsService } from './reset-params.service';

describe('ResetParamsService', () => {
  afterEach(() => history.replaceState(null, '', '/'));

  it('guarda token y email en memoria y los quita de la URL', () => {
    history.replaceState(null, '', '/reset-password?token=abc&email=ana%40example.org');
    const svc = new ResetParamsService();
    svc.capture();
    expect(svc.token).toBe('abc');
    expect(svc.email).toBe('ana@example.org');
    expect(location.search).toBe('');
    expect(location.pathname).toBe('/reset-password');
  });

  it('no toca otras rutas', () => {
    history.replaceState(null, '', '/login?returnUrl=%2F');
    const svc = new ResetParamsService();
    svc.capture();
    expect(svc.token).toBeNull();
    expect(location.search).toBe('?returnUrl=%2F');
  });
});
