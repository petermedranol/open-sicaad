import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideIcons } from '@ng-icons/core';
import { Observable, Subject } from 'rxjs';
import { EnhancedSelectComponent, SelectOption } from './enhanced-select';
import { APP_ICONS } from './icons';

const many: SelectOption[] = ['Álamo', 'Berro', 'Cedro', 'Dátil', 'Encino', 'Fresno', 'Guayabo'].map((l) => ({ value: l.toLowerCase(), label: l }));
const few: SelectOption[] = many.slice(0, 3);

@Component({
  imports: [EnhancedSelectComponent],
  template: `<app-enhanced-select inputId="s" [options]="options()" [optionsLoader]="loader()" [multiple]="multiple()" [(value)]="value" [(values)]="values" [clearable]="true" />`,
})
class Host {
  options = signal<SelectOption[]>(many);
  loader = signal<((s: string) => Observable<SelectOption[]>) | null>(null);
  multiple = signal(false);
  value = signal<string | number | null>(null);
  values = signal<(string | number)[]>([]);
}

describe('EnhancedSelectComponent', () => {
  const opts = () => Array.from(document.querySelectorAll<HTMLElement>('[role=option]'));
  let f: ReturnType<typeof TestBed.createComponent<Host>>;
  const trigger = () => (f.nativeElement as HTMLElement).querySelector('button[role=combobox]') as HTMLButtonElement;
  const tick = (ms = 10) => { vi.advanceTimersByTime(ms); f.detectChanges(); };
  const key = (k: string) => (document.activeElement as HTMLElement).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }));

  beforeEach(() => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({ imports: [Host], providers: [provideIcons(APP_ICONS)] });
    f = TestBed.createComponent(Host);
    f.detectChanges();
  });
  afterEach(() => { f.destroy(); vi.useRealTimers(); });

  it('con más de 5 opciones aparece el buscador y filtra sin acentos', () => {
    trigger().click(); tick();
    expect(document.querySelector('input[role=searchbox]')).not.toBeNull();
    expect(opts().length).toBe(7);
    const input = document.querySelector<HTMLInputElement>('input[role=searchbox]')!;
    input.value = 'alamo'; input.dispatchEvent(new Event('input')); tick();
    expect(opts().map((o) => o.textContent!.trim())).toEqual(['Álamo']);
    input.value = 'zzz'; input.dispatchEvent(new Event('input')); tick();
    expect(document.body.textContent).toContain('Sin resultados');
  });

  it('con 5 o menos opciones no hay buscador', () => {
    f.componentInstance.options.set(few); f.detectChanges();
    trigger().click(); tick();
    expect(document.querySelector('input[role=searchbox]')).toBeNull();
    expect(opts().length).toBe(3);
  });

  it('teclado: flechas, Enter elige y cierra, foco vuelve al botón; Escape cierra', () => {
    trigger().click(); tick();
    expect(trigger().getAttribute('aria-expanded')).toBe('true');
    key('ArrowDown'); key('ArrowDown'); key('Enter'); tick();
    expect(f.componentInstance.value()).toBe('cedro');
    expect(opts().length).toBe(0);
    expect(document.activeElement).toBe(trigger());
    expect(trigger().textContent).toContain('Cedro');
    trigger().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true })); tick();
    expect(opts().length).toBe(7);
    key('Escape'); tick();
    expect(opts().length).toBe(0);
  });

  it('limpiar la selección', () => {
    f.componentInstance.value.set('berro'); f.detectChanges();
    (f.nativeElement as HTMLElement).querySelector<HTMLElement>('[data-clear]')!.click(); f.detectChanges();
    expect(f.componentInstance.value()).toBeNull();
  });

  it('múltiple: alterna opciones, se mantiene abierto y resume la selección', () => {
    f.componentInstance.multiple.set(true); f.detectChanges();
    trigger().click(); tick();
    opts()[0].click(); opts()[2].click(); tick();
    expect(f.componentInstance.values()).toEqual(['álamo', 'cedro']);
    expect(opts().length).toBe(7); // sigue abierto
    opts()[0].click(); tick();
    expect(f.componentInstance.values()).toEqual(['cedro']);
    opts()[1].click(); opts()[3].click(); tick();
    expect(trigger().textContent).toContain('3 seleccionados');
    expect(document.querySelector('[role=listbox]')!.getAttribute('aria-multiselectable')).toBe('true');
  });

  it('asíncrono: debounce, cancela la petición previa y muestra resultados', () => {
    const subs: { term: string; s: Subject<SelectOption[]>; unsub: boolean }[] = [];
    f.componentInstance.loader.set((term: string) => new Observable<SelectOption[]>((sub) => {
      const rec = { term, s: new Subject<SelectOption[]>(), unsub: false };
      subs.push(rec);
      const inner = rec.s.subscribe((v) => sub.next(v));
      return () => { rec.unsub = true; inner.unsubscribe(); };
    }));
    f.detectChanges();
    trigger().click(); tick();
    expect(subs.length).toBe(1); // carga inicial (sin término)
    const input = document.querySelector<HTMLInputElement>('input[role=searchbox]')!;
    input.value = 'a'; input.dispatchEvent(new Event('input')); tick(100);
    input.value = 'an'; input.dispatchEvent(new Event('input')); tick(100);
    expect(subs.length).toBe(1); // debounce: aún no
    tick(250);
    expect(subs.length).toBe(2);
    expect(subs[1].term).toBe('an');
    expect(subs[0].unsub).toBe(true); // cancela la anterior
    subs[1].s.next([{ value: 1, label: 'Ana' }]); tick();
    expect(opts().map((o) => o.textContent!.trim())).toEqual(['Ana']);
    opts()[0].click(); tick();
    expect(f.componentInstance.value()).toBe(1);
    expect(trigger().textContent).toContain('Ana'); // la etiqueta se recuerda aunque cambie la lista
  });
});
