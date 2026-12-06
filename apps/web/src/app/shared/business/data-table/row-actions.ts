import { Overlay, OverlayModule, OverlayRef } from '@angular/cdk/overlay';
import { TemplatePortal } from '@angular/cdk/portal';
import { ChangeDetectionStrategy, Component, DestroyRef, TemplateRef, ViewContainerRef, computed, inject, input, signal, viewChild } from '@angular/core';
import { NgIcon } from '@ng-icons/core';
import { TableAction } from './table-builder';

/** Menú ⋮ de una fila (CDK Overlay). Flechas/Home/End navegan, Enter activa, Escape cierra y devuelve el foco. */
@Component({
  selector: 'app-row-actions',
  imports: [NgIcon, OverlayModule],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (visible().length) {
      <button #trigger type="button" class="btn btn-ghost btn-sm btn-square" aria-haspopup="menu" [attr.aria-expanded]="open()"
        [attr.aria-label]="'Acciones para ' + rowLabel()" (click)="toggle(trigger)" (keydown)="onTriggerKey($event, trigger)">
        <ng-icon name="lucideEllipsisVertical" size="18" aria-hidden="true" />
      </button>
    }
    <ng-template #panel>
      <div role="menu" tabindex="-1" class="surface-card min-w-48 p-1" [attr.aria-label]="'Acciones para ' + rowLabel()" (keydown)="onMenuKey($event)">
        @for (a of normal(); track a.id) {
          <button type="button" role="menuitem" class="row-item" [attr.data-action]="a.id" (click)="run(a)">
            <ng-icon [name]="a.icon" size="16" aria-hidden="true" />{{ a.label }}
          </button>
        }
        @if (normal().length && danger().length) { <div role="separator" class="my-1 border-t border-line"></div> }
        @for (a of danger(); track a.id) {
          <button type="button" role="menuitem" class="row-item text-error" [attr.data-action]="a.id" (click)="run(a)">
            <ng-icon [name]="a.icon" size="16" aria-hidden="true" />{{ a.label }}
          </button>
        }
      </div>
    </ng-template>
  `,
  styles: `
    .row-item { display: flex; width: 100%; align-items: center; gap: 0.5rem; padding: 0.5rem 0.75rem; border-radius: var(--radius-field); font-size: 0.875rem; text-align: left; cursor: pointer; }
    .row-item:hover, .row-item:focus-visible { background: var(--color-base-300); }
  `,
})
export class RowActionsComponent<T> {
  readonly actions = input.required<TableAction<T>[]>();
  readonly row = input.required<T>();
  /** Nombre legible de la fila para el aria-label. */
  readonly rowLabel = input('fila');

  private readonly overlay = inject(Overlay);
  private readonly vcr = inject(ViewContainerRef);
  private readonly panel = viewChild.required<TemplateRef<unknown>>('panel');
  private ref: OverlayRef | null = null;
  private origin: HTMLElement | null = null;
  protected readonly open = signal(false);

  protected readonly visible = computed(() => this.actions().filter((a) => !a.visible || a.visible(this.row())));
  protected readonly normal = computed(() => this.visible().filter((a) => !a.danger));
  protected readonly danger = computed(() => this.visible().filter((a) => a.danger));

  constructor() {
    inject(DestroyRef).onDestroy(() => this.close(false));
  }

  protected toggle(trigger: HTMLElement): void {
    if (this.open()) this.close(true);
    else this.openMenu(trigger);
  }

  protected onTriggerKey(ev: KeyboardEvent, trigger: HTMLElement): void {
    if (ev.key === 'ArrowDown') {
      ev.preventDefault();
      this.openMenu(trigger);
    }
  }

  private openMenu(trigger: HTMLElement): void {
    if (this.ref) return;
    this.origin = trigger;
    this.ref = this.overlay.create({
      hasBackdrop: true,
      backdropClass: 'cdk-overlay-transparent-backdrop',
      scrollStrategy: this.overlay.scrollStrategies.close(),
      positionStrategy: this.overlay.position().flexibleConnectedTo(trigger).withPositions([
        { originX: 'end', originY: 'bottom', overlayX: 'end', overlayY: 'top', offsetY: 4 },
        { originX: 'end', originY: 'top', overlayX: 'end', overlayY: 'bottom', offsetY: -4 },
      ]),
    });
    this.ref.backdropClick().subscribe(() => this.close(true));
    this.ref.attach(new TemplatePortal(this.panel(), this.vcr));
    this.open.set(true);
    setTimeout(() => this.items()[0]?.focus());
  }

  protected close(restoreFocus: boolean): void {
    this.ref?.dispose();
    this.ref = null;
    this.open.set(false);
    if (restoreFocus) this.origin?.focus();
  }

  protected run(a: TableAction<T>): void {
    this.close(true);
    a.handler(this.row());
  }

  protected onMenuKey(ev: KeyboardEvent): void {
    const items = this.items();
    const i = items.indexOf(document.activeElement as HTMLElement);
    switch (ev.key) {
      case 'ArrowDown': ev.preventDefault(); items[(i + 1) % items.length]?.focus(); break;
      case 'ArrowUp': ev.preventDefault(); items[(i - 1 + items.length) % items.length]?.focus(); break;
      case 'Home': ev.preventDefault(); items[0]?.focus(); break;
      case 'End': ev.preventDefault(); items[items.length - 1]?.focus(); break;
      case 'Escape': ev.preventDefault(); ev.stopPropagation(); this.close(true); break;
      case 'Tab': this.close(false); break;
    }
  }

  private items(): HTMLElement[] {
    return this.ref ? Array.from(this.ref.overlayElement.querySelectorAll<HTMLElement>('[role=menuitem]')) : [];
  }
}
