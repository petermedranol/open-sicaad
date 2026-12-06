import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { provideIcons } from '@ng-icons/core';
import { MenuNode } from '../../core/models/api';
import { APP_ICONS, lucideName } from './icons';
import { SidebarMenuComponent } from './sidebar-menu';

const tree: MenuNode[] = [
  { key: 'dashboard', label: 'Inicio', icon: 'layout-dashboard', route: '/', level: 'reader', is_self: false, children: [] },
  { key: 'settings', label: 'Configuración', icon: 'settings', route: null, level: 'reader', is_self: false,
    children: [{ key: 'settings.security', label: 'Seguridad', icon: 'shield-check', route: '/settings/security', level: 'reader', is_self: false, children: [] }] },
];

describe('SidebarMenuComponent', () => {
  function render(collapsed = false) {
    TestBed.configureTestingModule({ imports: [SidebarMenuComponent], providers: [provideRouter([]), provideIcons(APP_ICONS)] });
    const f = TestBed.createComponent(SidebarMenuComponent);
    f.componentRef.setInput('nodes', tree);
    f.componentRef.setInput('collapsed', collapsed);
    f.detectChanges();
    return f.nativeElement as HTMLElement;
  }

  it('renderiza el árbol: grupo con hijos y enlaces con su ruta', () => {
    const el = render();
    expect(el.querySelector('[data-menu="dashboard"]')?.getAttribute('href')).toBe('/');
    expect(el.querySelector('button[data-menu="settings"]')?.textContent).toContain('Configuración');
    expect(el.querySelector('a[data-menu="settings.security"]')?.getAttribute('href')).toBe('/settings/security');
    expect(el.querySelectorAll('ng-icon').length).toBeGreaterThanOrEqual(4);
  });

  it('colapsado oculta los hijos y deja el nombre en aria-label', () => {
    const el = render(true);
    expect(el.querySelector('a[data-menu="settings.security"]')).toBeNull();
    expect(el.querySelector('[data-menu="dashboard"]')?.getAttribute('aria-label')).toBe('Inicio');
  });

  it('lucideName traduce kebab-case y cae en círculo si no existe', () => {
    expect(lucideName('layout-dashboard')).toBe('lucideLayoutDashboard');
    expect(lucideName('inexistente')).toBe('lucideCircle');
    expect(lucideName(null)).toBe('lucideCircle');
    expect(lucideName('home')).toBe('lucideHome');
    expect(lucideName('shield')).toBe('lucideShield');
  });
});

describe('SidebarMenuComponent colapsado (flyout)', () => {
  const panelEl = () => document.querySelector('[role=menu]') as HTMLElement | null;
  let fixture: ReturnType<typeof TestBed.createComponent<SidebarMenuComponent>>;

  beforeEach(() => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({ imports: [SidebarMenuComponent], providers: [provideRouter([]), provideIcons(APP_ICONS)] });
    fixture = TestBed.createComponent(SidebarMenuComponent);
    fixture.componentRef.setInput('nodes', tree);
    fixture.componentRef.setInput('collapsed', true);
    fixture.detectChanges();
  });
  afterEach(() => {
    fixture.destroy();
    vi.useRealTimers();
  });

  const trigger = () => (fixture.nativeElement as HTMLElement).querySelector('button[data-menu="settings"]') as HTMLButtonElement;
  const tick = (ms: number) => { vi.advanceTimersByTime(ms); fixture.detectChanges(); };

  it('hover abre tras un retardo, muestra título e hijos, y cierra al salir', () => {
    trigger().dispatchEvent(new Event('mouseenter'));
    tick(50);
    expect(panelEl()).toBeNull(); // aún no: evita parpadeo
    tick(100);
    expect(panelEl()?.textContent).toContain('Configuración');
    expect(panelEl()?.querySelector('[role=menuitem]')?.textContent).toContain('Seguridad');
    expect(trigger().getAttribute('aria-expanded')).toBe('true');
    trigger().dispatchEvent(new Event('mouseleave'));
    tick(100);
    expect(panelEl()).not.toBeNull(); // tolerancia al cruzar el hueco
    tick(300);
    expect(panelEl()).toBeNull();
  });

  it('entrar al panel cancela el cierre', () => {
    trigger().dispatchEvent(new Event('mouseenter'));
    tick(130);
    trigger().dispatchEvent(new Event('mouseleave'));
    tick(100);
    panelEl()!.dispatchEvent(new Event('mouseenter'));
    tick(500);
    expect(panelEl()).not.toBeNull();
  });

  it('Enter abre y enfoca el primer ítem; Escape cierra y devuelve el foco al ícono', () => {
    trigger().focus();
    trigger().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    tick(10);
    expect(panelEl()).not.toBeNull();
    expect(document.activeElement?.getAttribute('data-menu')).toBe('settings.security');
    panelEl()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    tick(10);
    expect(panelEl()).toBeNull();
    expect(document.activeElement).toBe(trigger());
  });

  it('ArrowRight y clic también abren', () => {
    trigger().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    tick(10);
    expect(panelEl()).not.toBeNull();
    fixture.componentInstance['closeAll']();
    trigger().click();
    tick(10);
    expect(panelEl()).not.toBeNull();
  });

  it('al expandir el sidebar se cierra', () => {
    trigger().click();
    tick(10);
    fixture.componentRef.setInput('collapsed', false);
    fixture.detectChanges();
    tick(10);
    expect(panelEl()).toBeNull();
  });

  it('ítem sin hijos muestra tooltip con su nombre', () => {
    const a = (fixture.nativeElement as HTMLElement).querySelector('a[data-menu="dashboard"]') as HTMLElement;
    a.dispatchEvent(new Event('mouseenter'));
    tick(150);
    expect(document.querySelector('[role=tooltip]')?.textContent).toContain('Inicio');
  });
});
