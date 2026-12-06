import { Component } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideIcons } from '@ng-icons/core';
import { APP_ICONS } from '../../ui/icons';
import { RowActionsComponent } from './row-actions';
import { TableAction } from './table-builder';

interface R { id: number; active: boolean }
const edit = vi.fn();
const del = vi.fn();
const actions: TableAction<R>[] = [
  { id: 'edit', label: 'Editar', icon: 'lucidePencil', handler: edit },
  { id: 'hist', label: 'Historial', icon: 'lucideHistory', handler: vi.fn() },
  { id: 'del', label: 'Desactivar', icon: 'lucideCircleOff', danger: true, visible: (r) => r.active, handler: del },
];

@Component({
  imports: [RowActionsComponent],
  template: `<app-row-actions [actions]="actions" [row]="row" rowLabel="Ana Gómez" />`,
})
class Host { actions = actions; row: R = { id: 1, active: true }; }

describe('RowActionsComponent', () => {
  const menu = () => document.querySelector('[role=menu]') as HTMLElement | null;
  const trigger = (f: { nativeElement: HTMLElement }) => f.nativeElement.querySelector('button')!;
  beforeEach(() => {
    vi.useFakeTimers();
    edit.mockClear(); del.mockClear();
    TestBed.configureTestingModule({ imports: [Host], providers: [provideIcons(APP_ICONS)] });
  });
  afterEach(() => vi.useRealTimers());

  it('botón ⋮ con aria-label por fila; abre con clic y enfoca el primer ítem', () => {
    const f = TestBed.createComponent(Host);
    f.detectChanges();
    expect(trigger(f).getAttribute('aria-label')).toBe('Acciones para Ana Gómez');
    trigger(f).click();
    vi.advanceTimersByTime(10);
    expect(menu()).not.toBeNull();
    expect(document.activeElement?.textContent).toContain('Editar');
    f.destroy();
  });

  it('teclado: flechas navegan, Enter ejecuta, Escape cierra y devuelve el foco', () => {
    const f = TestBed.createComponent(Host);
    f.detectChanges();
    trigger(f).dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    vi.advanceTimersByTime(10);
    menu()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    expect(document.activeElement?.textContent).toContain('Historial');
    menu()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true }));
    expect(document.activeElement?.textContent).toContain('Desactivar');
    menu()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(trigger(f));
    trigger(f).click();
    vi.advanceTimersByTime(10);
    (document.activeElement as HTMLElement).click(); // Enter sobre un botón = clic
    expect(edit).toHaveBeenCalledWith({ id: 1, active: true });
    expect(menu()).toBeNull();
    f.destroy();
  });

  it('peligrosas en rojo, al final y separadas; `visible` oculta acciones', () => {
    const f = TestBed.createComponent(Host);
    f.detectChanges();
    trigger(f).click();
    vi.advanceTimersByTime(10);
    const items = Array.from(menu()!.querySelectorAll('[role=menuitem]'));
    expect(items.at(-1)!.classList.contains('text-error')).toBe(true);
    expect(menu()!.querySelector('[role=separator]')).not.toBeNull();
    f.destroy();

    const g = TestBed.createComponent(Host);
    g.componentInstance.row = { id: 2, active: false };
    g.detectChanges();
    trigger(g).click();
    vi.advanceTimersByTime(10);
    expect(menu()!.querySelector('[data-action=del]')).toBeNull();
    expect(menu()!.querySelector('[role=separator]')).toBeNull();
    g.destroy();
  });

  it('sin acciones visibles no renderiza el botón', () => {
    const f = TestBed.createComponent(Host);
    f.componentInstance.actions = [actions[2]];
    f.componentInstance.row = { id: 3, active: false };
    f.detectChanges();
    expect(f.nativeElement.querySelector('button')).toBeNull();
  });
});
