import { Overlay, OverlayModule, OverlayRef } from '@angular/cdk/overlay';
import { TemplatePortal } from '@angular/cdk/portal';
import { NgTemplateOutlet } from '@angular/common';
import {
  ChangeDetectionStrategy, Component, DestroyRef, TemplateRef, ViewContainerRef, effect, inject, input, signal, viewChild,
} from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { NavigationEnd, Router, RouterLink, RouterLinkActive } from '@angular/router';
import { NgIcon } from '@ng-icons/core';
import { filter } from 'rxjs';
import { MenuNode } from '../../core/models/api';
import { PreferencesService } from '../../core/services/preferences.service';
import { lucideName } from './icons';

const OPEN_DELAY = 120;
const CLOSE_DELAY = 280; // tolerancia para cruzar el hueco entre ícono y panel

interface Level {
  node: MenuNode;
  origin: HTMLElement;
  ref: OverlayRef;
}

/**
 * Árbol de menús del backend. Expandido: lista con grupos plegables.
 * Colapsado (modo ícono): menú flotante (CDK Overlay) con el título del grupo y sus hijos, en cascada;
 * tooltip con el nombre en ítems sin hijos.
 */
@Component({
  selector: 'app-sidebar-menu',
  imports: [RouterLink, RouterLinkActive, NgIcon, NgTemplateOutlet, OverlayModule],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <nav aria-label="Navegación principal" class="p-2">
      @if (!collapsed()) {
        <ul class="menu w-full gap-0.5 p-0">
          @for (node of nodes(); track node.key) {
            <ng-container *ngTemplateOutlet="item; context: { $implicit: node }" />
          }
        </ul>
      } @else {
        <ul class="flex flex-col items-center gap-1 p-0 m-0 list-none">
          @for (node of nodes(); track node.key) {
            <li>
              @if (node.children.length) {
                <button #trig type="button" class="rail-btn" [class.rail-active]="isActive(node)" [attr.data-menu]="node.key"
                  aria-haspopup="menu" [attr.aria-expanded]="isOpen(node)" [attr.aria-label]="node.label"
                  (mouseenter)="hoverOpen(node, trig)" (mouseleave)="scheduleClose()" (focus)="cancelClose()"
                  (click)="openNow(node, trig, true)" (keydown)="onTriggerKey($event, node, trig)">
                  <ng-icon [name]="icon(node.icon)" size="20" aria-hidden="true" />
                </button>
              } @else if (node.route) {
                <a #trig [routerLink]="node.route" class="rail-btn" [class.rail-active]="isActive(node)" [attr.data-menu]="node.key"
                  [attr.aria-label]="node.label" [attr.aria-current]="isActive(node) ? 'page' : null"
                  (mouseenter)="hoverOpen(node, trig)" (mouseleave)="scheduleClose()" (focus)="openNow(node, trig, false)" (blur)="scheduleClose()">
                  <ng-icon [name]="icon(node.icon)" size="20" aria-hidden="true" />
                </a>
              }
            </li>
          }
        </ul>
      }
    </nav>

    <ng-template #item let-node>
      <li>
        @if (node.children.length) {
          <button type="button" class="justify-between" [attr.aria-expanded]="isExpanded(node.key)" (click)="toggle(node.key)" [attr.data-menu]="node.key">
            <span class="flex items-center gap-2">
              <ng-icon [name]="icon(node.icon)" size="18" aria-hidden="true" />
              <span>{{ node.label }}</span>
            </span>
            <ng-icon [name]="isExpanded(node.key) ? 'lucideChevronDown' : 'lucideChevronRight'" size="14" aria-hidden="true" />
          </button>
          @if (isExpanded(node.key)) {
            <ul>
              @for (child of node.children; track child.key) {
                <ng-container *ngTemplateOutlet="item; context: { $implicit: child }" />
              }
            </ul>
          }
        } @else if (node.route) {
          <a [routerLink]="node.route" routerLinkActive="menu-active" [attr.data-menu]="node.key">
            <ng-icon [name]="icon(node.icon)" size="18" aria-hidden="true" />
            <span>{{ node.label }}</span>
          </a>
        }
      </li>
    </ng-template>

    <!-- Contenido de cada nivel del flyout -->
    <ng-template #panel let-node let-level="level">
      @if (node.children.length) {
        <div role="menu" tabindex="-1" class="flyout surface-card min-w-56 p-1.5" [attr.aria-label]="node.label" [attr.data-flyout]="node.key"
          (mouseenter)="cancelClose()" (mouseleave)="scheduleClose()" (keydown)="onPanelKey($event, level)">
          <div class="px-3 py-2 text-xs font-semibold uppercase tracking-wide text-primary" aria-hidden="true">{{ node.label }}</div>
          @for (child of node.children; track child.key) {
            @if (child.children.length) {
              <button #sub type="button" role="menuitem" class="flyout-item w-full justify-between" [class.flyout-active]="isActive(child)"
                aria-haspopup="menu" [attr.aria-expanded]="isOpen(child)" [attr.data-menu]="child.key"
                (mouseenter)="hoverOpen(child, sub, level + 1)" (click)="openNow(child, sub, true, level + 1)">
                <span class="flex items-center gap-2"><ng-icon [name]="icon(child.icon)" size="16" aria-hidden="true" />{{ child.label }}</span>
                <ng-icon name="lucideChevronRight" size="14" aria-hidden="true" />
              </button>
            } @else if (child.route) {
              <a role="menuitem" class="flyout-item" [routerLink]="child.route" [class.flyout-active]="isActive(child)"
                [attr.aria-current]="isActive(child) ? 'page' : null" [attr.data-menu]="child.key" (mouseenter)="closeFrom(level + 1)">
                <ng-icon [name]="icon(child.icon)" size="16" aria-hidden="true" />{{ child.label }}
              </a>
            }
          }
        </div>
      } @else {
        <div role="tooltip" class="flyout surface-card px-3 py-1.5 text-sm whitespace-nowrap">{{ node.label }}</div>
      }
    </ng-template>
  `,
  styles: `
    .rail-btn { display: flex; align-items: center; justify-content: center; width: 2.5rem; height: 2.5rem; border-radius: var(--radius-field); color: inherit; cursor: pointer; }
    .rail-btn:hover { background: var(--color-base-300); }
    .flyout-item { display: flex; align-items: center; gap: 0.5rem; padding: 0.5rem 0.75rem; border-radius: var(--radius-field); font-size: 0.875rem; color: inherit; text-decoration: none; cursor: pointer; text-align: left; }
    .flyout-item:hover { background: var(--color-base-300); }
    .flyout-active { background: color-mix(in oklab, var(--color-primary) 14%, transparent); color: var(--color-primary); font-weight: 500; }
    .rail-active { background: color-mix(in oklab, var(--color-primary) 14%, transparent); color: var(--color-primary); }
  `,
})
export class SidebarMenuComponent {
  readonly nodes = input.required<MenuNode[]>();
  readonly collapsed = input(false);

  private readonly overlay = inject(Overlay);
  private readonly vcr = inject(ViewContainerRef);
  private readonly router = inject(Router);
  private readonly panel = viewChild.required<TemplateRef<unknown>>('panel');
  private readonly prefs = inject(PreferencesService);
  private readonly url = signal(this.router.url);
  private readonly levels: Level[] = [];
  /** Claves abiertas (para aria-expanded). */
  private readonly openKeys = signal<string[]>([]);
  private openTimer?: ReturnType<typeof setTimeout>;
  private closeTimer?: ReturnType<typeof setTimeout>;

  protected icon = lucideName;

  constructor() {
    const destroyRef = inject(DestroyRef);
    this.router.events
      .pipe(filter((e) => e instanceof NavigationEnd), takeUntilDestroyed(destroyRef))
      .subscribe(() => {
        this.url.set(this.router.url);
        this.closeAll();
      });
    effect(() => {
      if (!this.collapsed()) this.closeAll(); // al expandir el sidebar
    });
    destroyRef.onDestroy(() => this.closeAll());
  }

  // --- Modo expandido ---
  protected isExpanded(key: string): boolean {
    return this.prefs.get<Record<string, boolean>>('sidebar.expandedGroups', {})[key] ?? true;
  }
  protected toggle(key: string): void {
    const cur = this.prefs.get<Record<string, boolean>>('sidebar.expandedGroups', {});
    this.prefs.set('sidebar.expandedGroups', { ...cur, [key]: !this.isExpanded(key) });
  }

  // --- Estado activo ---
  protected isActive(node: MenuNode): boolean {
    this.url();
    if (node.route && node.route !== '/' && this.router.isActive(node.route, { paths: 'subset', queryParams: 'ignored', fragment: 'ignored', matrixParams: 'ignored' })) return true;
    if (node.route === '/' && this.router.url.split('?')[0] === '/') return true;
    return node.children.some((c) => this.isActive(c));
  }

  protected isOpen(node: MenuNode): boolean {
    return this.openKeys().includes(node.key);
  }

  // --- Flyout ---
  protected hoverOpen(node: MenuNode, origin: HTMLElement, level = 0): void {
    this.cancelClose();
    clearTimeout(this.openTimer);
    this.openTimer = setTimeout(() => this.openNow(node, origin, false, level), OPEN_DELAY);
  }

  protected openNow(node: MenuNode, origin: HTMLElement, focusFirst: boolean, level = 0): void {
    this.cancelClose();
    clearTimeout(this.openTimer);
    if (this.levels[level]?.node.key === node.key) {
      if (focusFirst) this.focusItem(level, 0);
      return;
    }
    this.closeFrom(level);
    const ref = this.overlay.create({
      positionStrategy: this.overlay
        .position()
        .flexibleConnectedTo(origin)
        .withPositions([
          { originX: 'end', originY: 'top', overlayX: 'start', overlayY: 'top', offsetX: 6 },
          { originX: 'end', originY: 'bottom', overlayX: 'start', overlayY: 'bottom', offsetX: 6 },
        ])
        .withPush(true),
      scrollStrategy: this.overlay.scrollStrategies.close(),
    });
    ref.attach(new TemplatePortal(this.panel(), this.vcr, { $implicit: node, level }));
    this.levels[level] = { node, origin, ref };
    this.openKeys.set(this.levels.map((l) => l.node.key));
    if (focusFirst) setTimeout(() => this.focusItem(level, 0));
  }

  protected scheduleClose(): void {
    this.cancelClose();
    clearTimeout(this.openTimer);
    this.closeTimer = setTimeout(() => this.closeAll(), CLOSE_DELAY);
  }

  protected cancelClose(): void {
    clearTimeout(this.closeTimer);
  }

  protected closeFrom(level: number): void {
    while (this.levels.length > level) this.levels.pop()?.ref.dispose();
    this.openKeys.set(this.levels.map((l) => l.node.key));
  }

  protected closeAll(): void {
    clearTimeout(this.openTimer);
    clearTimeout(this.closeTimer);
    this.closeFrom(0);
  }

  // --- Teclado ---
  protected onTriggerKey(ev: KeyboardEvent, node: MenuNode, trig: HTMLElement): void {
    if (['Enter', ' ', 'ArrowRight'].includes(ev.key)) {
      ev.preventDefault();
      this.openNow(node, trig, true);
    } else if (ev.key === 'Escape') {
      this.closeAll();
    }
  }

  protected onPanelKey(ev: KeyboardEvent, level: number): void {
    const items = this.items(level);
    const idx = items.indexOf(document.activeElement as HTMLElement);
    switch (ev.key) {
      case 'ArrowDown': ev.preventDefault(); items[(idx + 1) % items.length]?.focus(); break;
      case 'ArrowUp': ev.preventDefault(); items[(idx - 1 + items.length) % items.length]?.focus(); break;
      case 'ArrowRight': {
        const cur = document.activeElement as HTMLElement | null;
        if (cur?.getAttribute('aria-haspopup') === 'menu') { ev.preventDefault(); cur.click(); }
        break;
      }
      case 'ArrowLeft':
        if (level > 0) { ev.preventDefault(); this.closeLevelAndFocus(level); }
        break;
      case 'Escape':
        ev.preventDefault();
        ev.stopPropagation();
        this.closeLevelAndFocus(0);
        break;
    }
  }

  private closeLevelAndFocus(level: number): void {
    const origin = this.levels[level]?.origin;
    this.closeFrom(level);
    origin?.focus();
  }

  private items(level: number): HTMLElement[] {
    const el = this.levels[level]?.ref.overlayElement;
    return el ? Array.from(el.querySelectorAll<HTMLElement>('[role=menuitem]')) : [];
  }

  private focusItem(level: number, i: number): void {
    this.items(level)[i]?.focus();
  }
}
