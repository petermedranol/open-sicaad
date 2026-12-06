import { A11yModule } from '@angular/cdk/a11y';
import { Overlay, OverlayModule, OverlayRef } from '@angular/cdk/overlay';
import { TemplatePortal } from '@angular/cdk/portal';
import {
  ChangeDetectionStrategy, Component, DestroyRef, TemplateRef, ViewContainerRef, computed, inject, input, model, signal, viewChild,
} from '@angular/core';
import { NgIcon } from '@ng-icons/core';
import { Observable, Subscription } from 'rxjs';

export interface SelectOption {
  value: string | number;
  label: string;
  description?: string;
  disabled?: boolean;
}

export type SelectValue = string | number | null;

/** Con más de este número de opciones la búsqueda es obligatoria. */
export const SEARCH_THRESHOLD = 5;
const ASYNC_DEBOUNCE_MS = 250;
const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/**
 * Select con búsqueda (patrón combobox/listbox accesible), simple o múltiple, opciones locales o asíncronas.
 * - Simple: `[(value)]` = valor | null. Múltiple (`multiple`): `[(values)]` = array.
 * - Local: `[options]`. Asíncrono: `[optionsLoader]="(search) => Observable<SelectOption[]>"` (cancela la petición previa).
 */
@Component({
  selector: 'app-enhanced-select',
  imports: [NgIcon, OverlayModule, A11yModule],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <button #trigger type="button" class="select select-bordered w-full justify-between text-left" role="combobox"
      [id]="inputId()" aria-haspopup="listbox" [attr.aria-expanded]="isOpen()" [attr.aria-controls]="isOpen() ? listId : null"
      [attr.aria-label]="ariaLabel() || null" [disabled]="disabled()" (click)="toggle(trigger)" (keydown)="onTriggerKey($event, trigger)">
      <span class="truncate" [class.opacity-60]="!hasSelection()">{{ summary() }}</span>
      @if (clearable() && hasSelection() && !disabled()) {
        <span role="button" tabindex="-1" class="ml-auto mr-1 opacity-60 hover:opacity-100" aria-label="Limpiar selección" data-clear
          (click)="clear($event)"><ng-icon name="lucideX" size="14" aria-hidden="true" /></span>
      }
    </button>

    <ng-template #panel>
      <div class="surface-card w-full p-1.5" tabindex="-1" [style.min-width.px]="width()" cdkTrapFocus (keydown)="onPanelKey($event)">
        @if (searchable()) {
          <div class="relative mb-1">
            <ng-icon name="lucideSearch" size="14" class="absolute left-2.5 top-3 z-10 opacity-60" aria-hidden="true" />
            <input #search type="text" class="input input-sm w-full pl-8" role="searchbox" placeholder="Buscar" aria-label="Buscar opciones"
              [attr.aria-controls]="listId" [attr.aria-activedescendant]="activeId()" autocomplete="off"
              [value]="query()" (input)="onSearch($any($event.target).value)" />
          </div>
        }
        <ul [id]="listId" role="listbox" class="max-h-56 overflow-auto" [attr.aria-multiselectable]="multiple()" [attr.tabindex]="searchable() ? null : 0"
          [attr.aria-activedescendant]="searchable() ? null : activeId()">
          @for (o of visibleOptions(); track o.value; let i = $index) {
            <li role="option" class="opt" [id]="listId + '-' + i" [class.opt-active]="i === active()" [class.opt-selected]="isSelected(o)"
              [attr.aria-selected]="isSelected(o)" [attr.aria-disabled]="o.disabled ? 'true' : null" (mousemove)="active.set(i)" (click)="choose(o)" (keydown.enter)="choose(o)" tabindex="-1">
              <span class="flex-1 min-w-0">
                <span class="block truncate">{{ o.label }}</span>
                @if (o.description) { <span class="block truncate text-xs opacity-60">{{ o.description }}</span> }
              </span>
              @if (isSelected(o)) { <ng-icon name="lucideCheck" size="14" aria-hidden="true" /> }
            </li>
          } @empty {
            <li class="px-3 py-2 text-sm opacity-60" role="presentation">{{ loading() ? 'Buscando…' : 'Sin resultados' }}</li>
          }
        </ul>
        <p class="sr-only" aria-live="polite">{{ visibleOptions().length }} opciones</p>
      </div>
    </ng-template>
  `,
  styles: `
    .opt { display: flex; align-items: center; gap: 0.5rem; padding: 0.5rem 0.75rem; border-radius: var(--radius-field); font-size: 0.875rem; cursor: pointer; }
    .opt-active { background: var(--color-base-300); }
    .opt-selected { color: var(--color-primary); font-weight: 500; }
    .opt[aria-disabled=true] { opacity: 0.5; cursor: not-allowed; }
  `,
})
export class EnhancedSelectComponent {
  private static seq = 0;
  protected readonly listId = `es-list-${++EnhancedSelectComponent.seq}`;

  /** Id del botón (también sirve para enfocar el campo desde `app-form-modal`). */
  readonly inputId = input<string>('');
  readonly options = input<SelectOption[]>([]);
  readonly optionsLoader = input<((search: string) => Observable<SelectOption[]>) | null>(null);
  readonly multiple = input(false);
  readonly placeholder = input('Selecciona…');
  readonly ariaLabel = input('');
  readonly clearable = input(false);
  readonly disabled = input(false);
  readonly value = model<SelectValue>(null);
  readonly values = model<(string | number)[]>([]);

  private readonly overlay = inject(Overlay);
  private readonly vcr = inject(ViewContainerRef);
  private readonly panel = viewChild.required<TemplateRef<unknown>>('panel');
  private ref: OverlayRef | null = null;
  private origin: HTMLElement | null = null;
  private asyncSub?: Subscription;
  private debounce?: ReturnType<typeof setTimeout>;

  protected readonly isOpen = signal(false);
  protected readonly query = signal('');
  protected readonly active = signal(0);
  protected readonly width = signal(224);
  protected readonly loading = signal(false);
  private readonly remote = signal<SelectOption[]>([]);
  /** Opciones ya elegidas (para mostrar su etiqueta aunque la búsqueda asíncrona cambie la lista). */
  private readonly known = signal<Map<string | number, SelectOption>>(new Map());

  protected readonly searchable = computed(() => !!this.optionsLoader() || this.options().length > SEARCH_THRESHOLD);
  protected readonly visibleOptions = computed<SelectOption[]>(() => {
    if (this.optionsLoader()) return this.remote();
    const q = fold(this.query().trim());
    const all = this.options();
    return q ? all.filter((o) => fold(o.label).includes(q) || fold(o.description ?? '').includes(q)) : all;
  });
  protected readonly activeId = computed(() => (this.visibleOptions().length ? `${this.listId}-${this.active()}` : null));
  protected readonly hasSelection = computed(() => (this.multiple() ? this.values().length > 0 : this.value() !== null && this.value() !== undefined));
  protected readonly summary = computed(() => {
    if (!this.hasSelection()) return this.placeholder();
    const find = (v: string | number) => this.options().find((o) => o.value === v) ?? this.known().get(v);
    if (this.multiple()) {
      const labels = this.values().map((v) => find(v)?.label ?? String(v));
      return labels.length <= 2 ? labels.join(', ') : `${labels.length} seleccionados`;
    }
    const v = this.value() as string | number;
    return find(v)?.label ?? String(v);
  });

  constructor() {
    inject(DestroyRef).onDestroy(() => this.close(false));
  }

  protected isSelected(o: SelectOption): boolean {
    return this.multiple() ? this.values().includes(o.value) : this.value() === o.value;
  }

  protected toggle(trigger: HTMLElement): void {
    if (this.isOpen()) this.close(true);
    else this.openPanel(trigger);
  }

  protected onTriggerKey(ev: KeyboardEvent, trigger: HTMLElement): void {
    if (['ArrowDown', 'ArrowUp'].includes(ev.key)) {
      ev.preventDefault();
      this.openPanel(trigger);
    }
  }

  private openPanel(trigger: HTMLElement): void {
    if (this.ref || this.disabled()) return;
    this.origin = trigger;
    this.width.set(trigger.offsetWidth || 224);
    this.query.set('');
    this.active.set(Math.max(0, this.visibleOptions().findIndex((o) => this.isSelected(o))));
    this.ref = this.overlay.create({
      hasBackdrop: true,
      backdropClass: 'cdk-overlay-transparent-backdrop',
      scrollStrategy: this.overlay.scrollStrategies.reposition(),
      positionStrategy: this.overlay.position().flexibleConnectedTo(trigger).withPositions([
        { originX: 'start', originY: 'bottom', overlayX: 'start', overlayY: 'top', offsetY: 4 },
        { originX: 'start', originY: 'top', overlayX: 'start', overlayY: 'bottom', offsetY: -4 },
      ]),
    });
    this.ref.backdropClick().subscribe(() => this.close(true));
    this.ref.attach(new TemplatePortal(this.panel(), this.vcr));
    this.isOpen.set(true);
    if (this.optionsLoader()) this.fetch('');
    setTimeout(() => {
      const el = this.ref?.overlayElement;
      (el?.querySelector('input') ?? el?.querySelector<HTMLElement>('[role=listbox]'))?.focus();
    });
  }

  protected close(restoreFocus: boolean): void {
    clearTimeout(this.debounce);
    this.asyncSub?.unsubscribe();
    this.loading.set(false);
    this.ref?.dispose();
    this.ref = null;
    this.isOpen.set(false);
    if (restoreFocus) this.origin?.focus();
  }

  protected onSearch(text: string): void {
    this.query.set(text);
    this.active.set(0);
    if (!this.optionsLoader()) return;
    clearTimeout(this.debounce);
    this.debounce = setTimeout(() => this.fetch(text), ASYNC_DEBOUNCE_MS);
  }

  /** Búsqueda asíncrona: cancela la petición anterior. */
  private fetch(text: string): void {
    const loader = this.optionsLoader();
    if (!loader) return;
    this.asyncSub?.unsubscribe();
    this.loading.set(true);
    this.asyncSub = loader(text.trim()).subscribe({
      next: (opts) => { this.remote.set(opts); this.loading.set(false); },
      error: () => { this.remote.set([]); this.loading.set(false); },
    });
  }

  protected choose(o: SelectOption): void {
    if (o.disabled) return;
    this.known.update((m) => new Map(m).set(o.value, o));
    if (this.multiple()) {
      const cur = this.values();
      this.values.set(cur.includes(o.value) ? cur.filter((v) => v !== o.value) : [...cur, o.value]);
    } else {
      this.value.set(o.value);
      this.close(true);
    }
  }

  protected clear(ev: Event): void {
    ev.stopPropagation();
    if (this.multiple()) this.values.set([]);
    else this.value.set(null);
  }

  protected onPanelKey(ev: KeyboardEvent): void {
    const n = this.visibleOptions().length;
    switch (ev.key) {
      case 'ArrowDown': ev.preventDefault(); if (n) this.active.set((this.active() + 1) % n); this.scrollActive(); break;
      case 'ArrowUp': ev.preventDefault(); if (n) this.active.set((this.active() - 1 + n) % n); this.scrollActive(); break;
      case 'Home': if (!this.searchable()) { ev.preventDefault(); this.active.set(0); } break;
      case 'End': if (!this.searchable()) { ev.preventDefault(); this.active.set(Math.max(0, n - 1)); } break;
      case 'Enter': {
        ev.preventDefault();
        const o = this.visibleOptions()[this.active()];
        if (o) this.choose(o);
        break;
      }
      case 'Escape': ev.preventDefault(); ev.stopPropagation(); this.close(true); break;
      case 'Tab': this.close(false); break;
    }
  }

  private scrollActive(): void {
    setTimeout(() => this.ref?.overlayElement.querySelector(`#${this.listId}-${this.active()}`)?.scrollIntoView?.({ block: 'nearest' }));
  }
}
