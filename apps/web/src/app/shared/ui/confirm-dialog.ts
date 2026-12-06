import { A11yModule } from '@angular/cdk/a11y';
import { ChangeDetectionStrategy, Component, input, output } from '@angular/core';

/** Modal daisyUI (nunca confirm()/alert() nativos). El contenido va proyectado. */
@Component({
  selector: 'app-confirm-dialog',
  imports: [A11yModule],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="modal modal-open" role="dialog" aria-modal="true" [attr.aria-labelledby]="'dlg-title-' + uid" (keydown.escape)="closed.emit()">
      <div class="modal-box surface-card" cdkTrapFocus [cdkTrapFocusAutoCapture]="true">
        <h3 class="text-lg font-semibold" [id]="'dlg-title-' + uid">{{ title() }}</h3>
        @if (message()) {
          <p class="py-2 text-sm opacity-80">{{ message() }}</p>
        }
        <div class="py-2"><ng-content /></div>
        <div class="modal-action">
          <button type="button" class="btn btn-ghost" (click)="closed.emit()" [disabled]="busy()">Cancelar</button>
          <button type="button" class="btn" [class]="danger() ? 'btn-error' : 'btn-primary'" (click)="confirmed.emit()" [disabled]="busy() || confirmDisabled()">
            @if (busy()) { <span class="loading loading-spinner loading-xs"></span> }
            {{ confirmLabel() }}
          </button>
        </div>
      </div>
      <div class="modal-backdrop bg-black/40" aria-hidden="true" (click)="closed.emit()"></div>
    </div>
  `,
})
export class ConfirmDialogComponent {
  private static seq = 0;
  protected readonly uid = ++ConfirmDialogComponent.seq;
  readonly title = input.required<string>();
  readonly message = input('');
  readonly confirmLabel = input('Confirmar');
  readonly danger = input(false);
  readonly busy = input(false);
  readonly confirmDisabled = input(false);
  readonly confirmed = output<void>();
  readonly closed = output<void>();
}
