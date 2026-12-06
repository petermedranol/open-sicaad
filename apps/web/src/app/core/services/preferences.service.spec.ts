import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { PreferencesService } from './preferences.service';

const wait = (ms = 0) => new Promise((r) => setTimeout(r, ms));
const KEY = (id: string | number) => `open-sicaad:prefs:${id}`;

function setup() {
  TestBed.configureTestingModule({ providers: [provideHttpClient(), provideHttpClientTesting()] });
  return { prefs: TestBed.inject(PreferencesService), http: TestBed.inject(HttpTestingController) };
}

describe('PreferencesService', () => {
  beforeEach(() => localStorage.clear());

  it('hidrata desde local y expone get/set genérico (persistiendo al instante)', async () => {
    localStorage.setItem(KEY(5), JSON.stringify({ values: { 'sidebar.collapsed': true }, updated_at: '2026-12-01T00:00:00Z' }));
    const { prefs, http } = setup();
    const h = prefs.hydrate(5);
    await wait();
    http.expectOne('/api/me/preferences').flush({ preferences: {}, updated_at: null });
    await h;
    expect(prefs.get('sidebar.collapsed', false)).toBe(true);
    prefs.set('tabla.orden', 'nombre');
    expect(JSON.parse(localStorage.getItem(KEY(5))!).values['tabla.orden']).toBe('nombre');
    expect(prefs.get('no.existe', 7)).toBe(7);
  });

  it('el servidor gana si es más reciente (y se guarda local)', async () => {
    localStorage.setItem(KEY(5), JSON.stringify({ values: { 'sidebar.collapsed': false }, updated_at: '2026-12-01T00:00:00Z' }));
    const { prefs, http } = setup();
    const h = prefs.hydrate(5);
    await wait();
    http.expectOne('/api/me/preferences').flush({ preferences: { 'sidebar.collapsed': true }, updated_at: '2026-12-05T00:00:00Z' });
    await h;
    expect(prefs.get('sidebar.collapsed', false)).toBe(true);
    expect(JSON.parse(localStorage.getItem(KEY(5))!).updated_at).toBe('2026-12-05T00:00:00Z');
  });

  it('lo local gana si es más reciente y se sube al servidor', async () => {
    localStorage.setItem(KEY(5), JSON.stringify({ values: { 'sidebar.collapsed': true }, updated_at: '2026-12-09T00:00:00Z' }));
    const { prefs, http } = setup();
    const h = prefs.hydrate(5);
    await wait();
    http.expectOne('/api/me/preferences').flush({ preferences: { 'sidebar.collapsed': false }, updated_at: '2026-12-05T00:00:00Z' });
    await h;
    expect(prefs.get('sidebar.collapsed', false)).toBe(true);
    await wait();
    const put = http.expectOne((r) => r.method === 'PUT');
    expect(put.request.body).toEqual({ preferences: { 'sidebar.collapsed': true } });
    put.flush({ updated_at: '2026-12-10T00:00:00Z' });
  });

  it('si el servidor falla (404), la app sigue con lo local', async () => {
    localStorage.setItem(KEY(5), JSON.stringify({ values: { 'sidebar.collapsed': true }, updated_at: null }));
    const { prefs, http } = setup();
    const h = prefs.hydrate(5);
    await wait();
    http.expectOne('/api/me/preferences').flush({}, { status: 404, statusText: 'Not Found' });
    await h;
    expect(prefs.get('sidebar.collapsed', false)).toBe(true);
  });

  it('evento storage de otra pestaña actualiza los signals', async () => {
    const { prefs, http } = setup();
    const h = prefs.hydrate(5);
    await wait();
    http.expectOne('/api/me/preferences').flush({ preferences: {}, updated_at: null });
    await h;
    window.dispatchEvent(new StorageEvent('storage', { key: KEY(5), newValue: JSON.stringify({ values: { 'sidebar.collapsed': true }, updated_at: '2026-12-06T00:00:00Z' }) }));
    expect(prefs.get('sidebar.collapsed', false)).toBe(true);
    window.dispatchEvent(new StorageEvent('storage', { key: KEY(99), newValue: JSON.stringify({ values: { x: 1 }, updated_at: null }) }));
    expect(prefs.get('x', 0)).toBe(0); // otra clave: se ignora
  });

  it('el tema se hereda del invitado al primer ingreso', async () => {
    localStorage.setItem(KEY('guest'), JSON.stringify({ values: { theme: 'open-sicaad-dark' }, updated_at: null }));
    const { prefs, http } = setup();
    const h = prefs.hydrate(8);
    await wait();
    http.expectOne('/api/me/preferences').flush({ preferences: {}, updated_at: null });
    await h;
    expect(prefs.get('theme', 'x')).toBe('open-sicaad-dark');
  });

  it('funciona si localStorage lanza', () => {
    const spy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => { throw new Error('cuota'); });
    const { prefs } = setup();
    expect(() => prefs.set('a', 1)).not.toThrow();
    expect(prefs.get('a', 0)).toBe(1);
    spy.mockRestore();
  });
});
