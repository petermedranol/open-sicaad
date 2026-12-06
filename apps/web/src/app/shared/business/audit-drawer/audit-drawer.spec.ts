import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideIcons } from '@ng-icons/core';
import { APP_ICONS } from '../../ui/icons';
import { AuditDrawerComponent } from './audit-drawer';

const wait = (ms = 0) => new Promise((r) => setTimeout(r, ms));
const entry = (id: number) => ({ id, action: 'updated', changes: { name: ['A', 'B'] }, actor: { id: 1, name: 'Ana' }, created_at: new Date().toISOString() });

describe('AuditDrawerComponent', () => {
  function setup() {
    TestBed.configureTestingModule({ providers: [provideHttpClient(), provideHttpClientTesting(), provideIcons(APP_ICONS)] });
    const f = TestBed.createComponent(AuditDrawerComponent);
    f.componentRef.setInput('entityType', 'user');
    f.componentRef.setInput('entityId', 5);
    return { f, http: TestBed.inject(HttpTestingController), el: f.nativeElement as HTMLElement };
  }

  it('no pide nada cerrado; al abrir lista la primera página con cambios antes → después', async () => {
    const { f, http, el } = setup();
    f.detectChanges();
    http.expectNone((r) => r.url.startsWith('/api/audit'));
    f.componentRef.setInput('open', true);
    f.detectChanges();
    await wait();
    const r = http.expectOne((x) => x.url === '/api/audit/user/5');
    expect(r.request.params.get('page')).toBe('1');
    r.flush({ data: [entry(3), entry(2)], meta: { page: 1, per_page: 10, total: 12, last_page: 2 } });
    await wait();
    f.detectChanges();
    expect(el.querySelectorAll('[data-testid=audit-entry]').length).toBe(2);
    expect(el.textContent).toContain('Actualizado');
    expect(el.textContent).toContain('Por Ana');
    expect(el.querySelector('[data-testid=audit-more]')).not.toBeNull();
  });

  it('"Cargar más" pide la página siguiente y concatena; al llegar al final desaparece', async () => {
    const { f, http, el } = setup();
    f.componentRef.setInput('open', true);
    f.detectChanges();
    await wait();
    http.expectOne((x) => x.url === '/api/audit/user/5').flush({ data: [entry(3)], meta: { page: 1, per_page: 10, total: 2, last_page: 2 } });
    await wait(); f.detectChanges();
    (el.querySelector('[data-testid=audit-more]') as HTMLElement).click();
    await wait();
    const r2 = http.expectOne((x) => x.url === '/api/audit/user/5');
    expect(r2.request.params.get('page')).toBe('2');
    r2.flush({ data: [entry(2)], meta: { page: 2, per_page: 10, total: 2, last_page: 2 } });
    await wait(); f.detectChanges();
    expect(el.querySelectorAll('[data-testid=audit-entry]').length).toBe(2);
    expect(el.querySelector('[data-testid=audit-more]')).toBeNull();
  });

  it('vacío y error con reintento', async () => {
    const { f, http, el } = setup();
    f.componentRef.setInput('open', true);
    f.detectChanges();
    await wait();
    http.expectOne((x) => x.url === '/api/audit/user/5').flush({}, { status: 500, statusText: 'err' });
    await wait(); f.detectChanges();
    expect(el.textContent).toContain('No se pudo cargar el historial.');
    (Array.from(el.querySelectorAll('button')).find((b) => b.textContent!.includes('Reintentar')) as HTMLElement).click();
    await wait();
    http.expectOne((x) => x.url === '/api/audit/user/5').flush({ data: [], meta: { page: 1, per_page: 10, total: 0, last_page: 1 } });
    await wait(); f.detectChanges();
    expect(el.querySelector('[data-testid=audit-empty]')).not.toBeNull();
  });
});
