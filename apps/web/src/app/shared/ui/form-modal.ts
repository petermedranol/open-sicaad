import { A11yModule } from '@angular/cdk/a11y';
import { ChangeDetectionStrategy, Component, ElementRef, effect, inject, input, output, signal, untracked } from '@angular/core';
import { ConfirmDialogComponent } from './confirm-dialog';

export type FieldErrors = Record<string, string[]>;

/** Convierte el cuerpo 422 del backend (`{ errors: { campo: [msgs] } }`) a `FieldErrors`. */
export function fieldErrorsFrom(err: unknown): FieldErrors {
  const body = (err as { error?: { errors?: FieldErrors } })?.error;
  return body?.errors && typeof body.errors === 'object' ? body.errors : {};
}

/**
 * Modal de formulario. Cuerpo proyectado (campos); el padre controla `dirty`, `busy` y `errors`.
 * - `(submitted)`: Enter o botón Guardar. `(closed)`: se cerró (ya confirmado si había cambios).
 * - Errores 422 por campo: pasar `[errors]`; los campos usan `<app-field-error field="email" />` y el
 *   primer campo con error recibe el foco (busca `#campo`, `[name=campo]` o `[data-field=campo]`).
 * - Escape / fondo / Cancelar con `dirty` pide confirmación antes de descartar.
 */
@Component({
  selector: 'app-form-modal',
  imports: [A11yModule, ConfirmDialogComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="modal modal-open" role="dialog" aria-modal="true" [attr.aria-labelledby]="'fm-title-' + uid" (keydown.escape)="requestClose()">
      <form class="modal-box surface-card max-h-[90vh] overflow-y-auto" novalidate cdkTrapFocus [cdkTrapFocusAutoCapture]="true" (submit)="onSubmit($event)">
        <h3 class="text-lg font-semibold" [id]="'fm-title-' + uid">{{ title() }}</h3>
        @if (description()) { <p class="mt-1 text-sm opacity-70">{{ description() }}</p> }
        @if (generalError()) {
          <div class="alert alert-soft alert-error mt-3" role="alert" data-testid="fm-general-error">{{ generalError() }}</div>
        }
        <div class="mt-4 flex flex-col gap-4"><ng-content /></div>
        <div class="modal-action">
          <button type="button" class="btn btn-ghost" [disabled]="busy()" (click)="requestClose()">Cancelar</button>
          <button type="submit" class="btn btn-primary" [disabled]="busy()" data-testid="fm-submit">
            @if (busy()) { <span class="loading loading-spinner loading-xs"></span> }
            {{ submitLabel() }}
          </button>
        </div>
      </form>
      <div class="modal-backdrop bg-black/40" aria-hidden="true" (click)="requestClose()"></div>
    </div>
    @if (confirmDiscard()) {
      <app-confirm-dialog title="¿Descartar los cambios?" message="Tienes cambios sin guardar. Si sales, se perderán." confirmLabel="Descartar" [danger]="true"
        (confirmed)="discard()" (closed)="confirmDiscard.set(false)" />
    }
  `,
})
export class FormModalComponent {
  private static seq = 0;
  protected readonly uid = ++FormModalComponent.seq;
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  readonly title = input.required<string>();
  readonly description = input('');
  readonly submitLabel = input('Guardar');
  readonly busy = input(false);
  /** Hay cambios sin guardar (lo calcula el formulario padre). */
  readonly dirty = input(false);
  readonly errors = input<FieldErrors>({});
  /** Error general (no ligado a un campo), p. ej. 500 o 403. */
  readonly generalError = input('');
  readonly submitted = output<void>();
  readonly closed = output<void>();
  protected readonly confirmDiscard = signal(false);

  constructor() {
    effect(() => {
      const keys = Object.keys(this.errors()).filter((k) => this.errors()[k]?.length);
      if (!keys.length) return;
      untracked(() => setTimeout(() => this.focusFirst(keys)));
    });
  }

  errorsFor(field: string): string[] {
    return this.errors()[field] ?? [];
  }

  protected onSubmit(ev: Event): void {
    ev.preventDefault();
    if (!this.busy()) this.submitted.emit();
  }

  protected requestClose(): void {
    if (this.busy()) return;
    if (this.dirty()) this.confirmDiscard.set(true);
    else this.closed.emit();
  }

  protected discard(): void {
    this.confirmDiscard.set(false);
    this.closed.emit();
  }

  /** Enfoca el primer campo con error, en el orden en que aparecen en el formulario. */
  private focusFirst(keys: string[]): void {
    const root = this.host.nativeElement;
    const found = keys
      .map((k) => root.querySelector<HTMLElement>(`[data-field="${CSS.escape(k)}"], [name="${CSS.escape(k)}"], #${CSS.escape(k)}`))
      .filter((e): e is HTMLElement => !!e);
    found.sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
    found[0]?.focus();
  }
}

/** Mensaje de error de un campo, dentro de `<app-form-modal>`: `<app-field-error field="email" />`. */
@Component({
  selector: 'app-field-error',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @for (m of modal.errorsFor(field()); track m) {
      <p class="mt-1 text-sm text-error" role="alert" [id]="field() + '-error'">{{ m }}</p>
    }
  `,
})
export class FieldErrorComponent {
  protected readonly modal = inject(FormModalComponent);
  readonly field = input.required<string>();
}
