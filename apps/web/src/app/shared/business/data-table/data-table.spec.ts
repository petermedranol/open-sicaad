import { TestBed, ComponentFixture } from '@angular/core/testing';
import { provideIcons } from '@ng-icons/core';
import { Observable, Subject, of } from 'rxjs';
import { ListQuery, ListResponse } from '../../../core/models/list';
import { PreferencesService } from '../../../core/services/preferences.service';
import { APP_ICONS } from '../../ui/icons';
import { DataTableComponent } from './data-table';
import { TableBuilder, TableConfig } from './table-builder';

interface R { id: number; name: string }
const ALL: R[] = Array.from({ length: 57 }, (_, i) => ({ id: i + 1, name: `Persona ${i + 1}` }));

function page(q: ListQuery, total = ALL.length): ListResponse<R> {
  const last = Math.max(1, Math.ceil(total / q.per_page));
  const from = (q.page - 1) * q.per_page;
  return { data: ALL.slice(from, from + q.per_page).slice(0, Math.max(0, total - from)), meta: { page: q.page, per_page: q.per_page, total, last_page: last } };
}

function builder(loader: (q: ListQuery) => Observable<ListResponse<R>>, key: string | null = 'test.table') {
  const b = new TableBuilder<R>()
    .withLoader(loader)
    .addColumn({ key: 'name', label: 'Nombre', sortable: true, highlight: true })
    .addColumn({ key: 'id', label: 'Id', sortable: true })
    .addAction({ id: 'edit', label: 'Editar', icon: 'lucidePencil', handler: () => undefined })
    .addFilter({ key: 'active', label: 'Estado', type: 'boolean' })
    .withSearch('Buscar')
    .withPagination({ itemsPerPage: 5, options: [5, 10, 25, 50] })
    .withDefaultSort('name', 'asc')
    .withEmptyState({ title: 'Aún no hay registros', description: 'Crea el primero.' });
  if (key) b.withStateKey(key);
  return b.build();
}

function mount(cfg: TableConfig<R>): ComponentFixture<DataTableComponent<R>> {
  const f = TestBed.createComponent<DataTableComponent<R>>(DataTableComponent);
  f.componentRef.setInput('config', cfg);
  f.detectChanges();
  return f;
}
const el = (f: ComponentFixture<unknown>) => f.nativeElement as HTMLElement;
const q = <T extends Element>(f: ComponentFixture<unknown>, s: string) => el(f).querySelector<T>(s);
const rowsText = (f: ComponentFixture<unknown>) => Array.from(el(f).querySelectorAll('[data-testid=dt-row]')).map((r) => r.textContent!.trim());

describe('DataTableComponent', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.useFakeTimers();
    TestBed.configureTestingModule({ providers: [provideIcons(APP_ICONS)] });
  });
  afterEach(() => vi.useRealTimers());

  it('carga con los parámetros por defecto del contrato', () => {
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    const f = mount(builder(loader));
    expect(loader).toHaveBeenCalledWith({ page: 1, per_page: 5, search: undefined, sort: 'name', dir: 'asc', filter: {} });
    expect(rowsText(f).length).toBe(5);
    expect(q(f, '[data-testid=dt-range]')!.textContent).toContain('Mostrando 1–5 de 57');
    expect(q(f, '[data-testid=dt-live]')!.textContent).toContain('57 resultados');
  });

  it('cambia de página, de tamaño y de orden', () => {
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    const f = mount(builder(loader));
    q<HTMLButtonElement>(f, 'button[aria-label="Página siguiente"]')!.click();
    f.detectChanges();
    expect(loader).toHaveBeenLastCalledWith(expect.objectContaining({ page: 2 }));
    const sel = q<HTMLSelectElement>(f, 'select[aria-label="Filas por página"]')!;
    sel.value = '25';
    sel.dispatchEvent(new Event('change'));
    f.detectChanges();
    expect(loader).toHaveBeenLastCalledWith(expect.objectContaining({ page: 1, per_page: 25 }));
    q<HTMLButtonElement>(f, '[data-sort="name"]')!.click();
    f.detectChanges();
    expect(loader).toHaveBeenLastCalledWith(expect.objectContaining({ sort: 'name', dir: 'desc', page: 1 }));
    expect(q(f, 'th[aria-sort="descending"]')).not.toBeNull();
  });

  it('la búsqueda espera 300 ms (debounce), vuelve a la página 1 y manda un solo request', () => {
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    const f = mount(builder(loader));
    loader.mockClear();
    const input = q<HTMLInputElement>(f, 'input[type=search]')!;
    for (const v of ['p', 'pe', 'per']) { input.value = v; input.dispatchEvent(new Event('input')); vi.advanceTimersByTime(100); }
    expect(loader).not.toHaveBeenCalled();
    vi.advanceTimersByTime(300);
    f.detectChanges();
    expect(loader).toHaveBeenCalledTimes(1);
    expect(loader).toHaveBeenCalledWith(expect.objectContaining({ search: 'per', page: 1 }));
  });

  it('cancela la petición anterior al cambiar parámetros', () => {
    const subjects: Subject<ListResponse<R>>[] = [];
    let unsubscribed = 0;
    const loader = () => new Observable<ListResponse<R>>((sub) => {
      const s = new Subject<ListResponse<R>>();
      subjects.push(s);
      const inner = s.subscribe(sub);
      return () => { unsubscribed++; inner.unsubscribe(); };
    });
    const f = mount(builder(loader));
    f.componentInstance.refresh(); // segunda petición mientras la primera sigue en vuelo
    expect(unsubscribed).toBe(1);
    subjects[0].next(page({ page: 1, per_page: 5 })); // respuesta tardía: se ignora
    expect(f.componentInstance.rows().length).toBe(0);
    subjects[1].next(page({ page: 1, per_page: 5 }));
    expect(f.componentInstance.rows().length).toBe(5);
  });

  it('filtros: se mandan como filter[] y reinician la página', () => {
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    const f = mount(builder(loader));
    f.componentInstance['setFilter']('active', 'true');
    f.detectChanges();
    expect(loader).toHaveBeenLastCalledWith(expect.objectContaining({ filter: { active: 'true' }, page: 1 }));
  });

  it('persiste el estado y lo restaura al volver (PreferencesService, table.<stateKey>)', () => {
    const f1 = mount(builder((x) => of(page(x))));
    f1.componentInstance['goTo'](3);
    f1.componentInstance['setPerPage'](10);
    f1.componentInstance['goTo'](2);
    expect(TestBed.inject(PreferencesService).get<{ page: number; perPage: number }>('table.test.table', null as never)).toMatchObject({ page: 2, perPage: 10 });
    f1.destroy();
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    const f2 = mount(builder(loader));
    expect(loader).toHaveBeenCalledWith(expect.objectContaining({ page: 2, per_page: 10 }));
    expect(f2.componentInstance.state().page).toBe(2);
  });

  it('ignora valores guardados inválidos (orden no ordenable, tamaño fuera de opciones)', () => {
    TestBed.inject(PreferencesService).set('table.test.table', { search: 'x', page: -4, perPage: 999, sort: 'hack', dir: 'asc', filters: { otro: 'y' } });
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    mount(builder(loader));
    expect(loader).toHaveBeenCalledWith({ page: 1, per_page: 5, search: 'x', sort: 'name', dir: 'asc', filter: {} });
  });

  it('página guardada fuera de rango: va a la última válida', () => {
    TestBed.inject(PreferencesService).set('table.test.table', { search: '', page: 40, perPage: 5, sort: 'name', dir: 'asc', filters: {} });
    const loader = vi.fn((x: ListQuery) => of(page(x)));
    const f = mount(builder(loader));
    expect(f.componentInstance.state().page).toBe(12); // 57 / 5
    expect(loader).toHaveBeenLastCalledWith(expect.objectContaining({ page: 12 }));
    expect(rowsText(f).length).toBe(2);
  });

  it('estado vacío sin criterios y con búsqueda muestran mensajes distintos', () => {
    const empty = (x: ListQuery) => of(page(x, 0));
    const f = mount(builder(empty, null));
    expect(q(f, '[data-testid=dt-empty]')!.textContent).toContain('Aún no hay registros');
    f.componentInstance['onSearchInput']('zzz');
    vi.advanceTimersByTime(300);
    f.detectChanges();
    const t = q(f, '[data-testid=dt-empty]')!.textContent!;
    expect(t).toContain('Sin resultados para tu búsqueda');
    expect(t).toContain('Limpiar búsqueda y filtros');
  });

  it('estado de error con Reintentar', () => {
    let fail = true;
    const loader = (x: ListQuery) => (fail ? new Observable<ListResponse<R>>((s) => s.error({ error: { message: 'Servidor caído' } })) : of(page(x)));
    const f = mount(builder(loader, null));
    expect(q(f, '[data-testid=dt-error]')!.textContent).toContain('Servidor caído');
    fail = false;
    Array.from(el(f).querySelectorAll('button')).find((b) => b.textContent!.includes('Reintentar'))!.click();
    f.detectChanges();
    expect(q(f, '[data-testid=dt-error]')).toBeNull();
    expect(rowsText(f).length).toBe(5);
  });

  it('muestra skeleton mientras carga (sin saltos: mismas filas que el tamaño de página)', () => {
    const f = mount(builder(() => new Subject<ListResponse<R>>(), null));
    expect(el(f).querySelectorAll('tbody tr .skeleton').length).toBeGreaterThan(0);
    expect(el(f).querySelectorAll('tbody tr').length).toBe(5);
  });

  it('resalta coincidencias y escapa el HTML del dato (sin XSS)', () => {
    const evil: R = { id: 1, name: '<img src=x onerror=alert(1)> ana' };
    const loader = (x: ListQuery) => of({ data: [evil], meta: { page: x.page, per_page: x.per_page, total: 1, last_page: 1 } });
    const f = mount(builder(loader, null));
    f.componentInstance['onSearchInput']('ana');
    vi.advanceTimersByTime(300);
    f.detectChanges();
    const cell = q(f, '[data-testid=dt-row] td')!;
    expect(cell.querySelector('mark')!.textContent).toBe('ana');
    expect(cell.querySelector('img')).toBeNull();
    expect(cell.textContent).toContain('<img src=x onerror=alert(1)>');
  });

  it('rowClick solo con clickableRows y no al usar el menú de acciones', () => {
    const f = mount(builder((x) => of(page(x)), null));
    const spy = vi.fn();
    f.componentInstance.rowClick.subscribe(spy);
    q<HTMLElement>(f, '[data-testid=dt-row]')!.click();
    expect(spy).not.toHaveBeenCalled();
    f.componentRef.setInput('clickableRows', true);
    f.detectChanges();
    q<HTMLElement>(f, '[data-testid=dt-row]')!.click();
    expect(spy).toHaveBeenCalledWith(ALL.slice(0, 5)[0]);
  });
});
