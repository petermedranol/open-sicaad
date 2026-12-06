import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideIcons } from '@ng-icons/core';
import { APP_ICONS } from './icons';
import { FieldErrorComponent, FieldErrors, FormModalComponent, fieldErrorsFrom } from './form-modal';

@Component({
  imports: [FormModalComponent, FieldErrorComponent],
  template: `
    <app-form-modal title="Nuevo usuario" [dirty]="dirty()" [busy]="busy()" [errors]="errors()" (submitted)="submitted()" (closed)="closed()">
      <div><input id="name" name="name" /><app-field-error field="name" /></div>
      <div><input id="email" name="email" /><app-field-error field="email" /></div>
    </app-form-modal>
  `,
})
class Host {
  dirty = signal(false);
  busy = signal(false);
  errors = signal<FieldErrors>({});
  submitted = vi.fn();
  closed = vi.fn();
}

describe('FormModalComponent', () => {
  let f: ReturnType<typeof TestBed.createComponent<Host>>;
  const root = () => f.nativeElement as HTMLElement;
  const tick = (ms = 10) => { vi.advanceTimersByTime(ms); f.detectChanges(); };

  beforeEach(() => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({ imports: [Host], providers: [provideIcons(APP_ICONS)] });
    f = TestBed.createComponent(Host);
    f.detectChanges();
  });
  afterEach(() => vi.useRealTimers());

  it('muestra errores 422 por campo y enfoca el primero (en orden del formulario)', () => {
    f.componentInstance.errors.set({ email: ['El correo ya está registrado.'], name: ['El nombre es obligatorio.'] });
    f.detectChanges(); tick();
    const msgs = Array.from(root().querySelectorAll('[role=alert]')).map((e) => e.textContent!.trim());
    expect(msgs).toEqual(['El nombre es obligatorio.', 'El correo ya está registrado.']);
    expect(document.activeElement?.id).toBe('name');
  });

  it('Enter/Guardar emite submitted; ocupado lo bloquea', () => {
    root().querySelector('form')!.dispatchEvent(new Event('submit'));
    expect(f.componentInstance.submitted).toHaveBeenCalledTimes(1);
    f.componentInstance.busy.set(true); f.detectChanges();
    root().querySelector('form')!.dispatchEvent(new Event('submit'));
    expect(f.componentInstance.submitted).toHaveBeenCalledTimes(1);
    expect((root().querySelector('[data-testid=fm-submit]') as HTMLButtonElement).disabled).toBe(true);
  });

  it('sin cambios, Escape cierra directo', () => {
    root().querySelector('.modal')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(f.componentInstance.closed).toHaveBeenCalledTimes(1);
  });

  it('con cambios pide confirmación: cancelar conserva, descartar cierra', () => {
    f.componentInstance.dirty.set(true); f.detectChanges();
    root().querySelector('.modal')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    f.detectChanges();
    expect(f.componentInstance.closed).not.toHaveBeenCalled();
    expect(root().textContent).toContain('¿Descartar los cambios?');
    const buttons = Array.from(root().querySelectorAll('app-confirm-dialog button'));
    (buttons.find((b) => b.textContent!.includes('Cancelar')) as HTMLElement).click(); f.detectChanges();
    expect(root().textContent).not.toContain('¿Descartar los cambios?');
    root().querySelector('.modal')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); f.detectChanges();
    (Array.from(root().querySelectorAll('app-confirm-dialog button')).find((b) => b.textContent!.includes('Descartar')) as HTMLElement).click();
    expect(f.componentInstance.closed).toHaveBeenCalledTimes(1);
  });

  it('fieldErrorsFrom extrae errors del 422', () => {
    expect(fieldErrorsFrom({ error: { errors: { email: ['x'] } } })).toEqual({ email: ['x'] });
    expect(fieldErrorsFrom({ error: { message: 'm' } })).toEqual({});
    expect(fieldErrorsFrom(null)).toEqual({});
  });
});
