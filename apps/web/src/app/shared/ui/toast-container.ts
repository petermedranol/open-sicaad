import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { NgIcon } from '@ng-icons/core';
import { ToastService } from '../../core/services/toast.service';

const ICON = { info: 'lucideInfo', success: 'lucideCircleCheck', warning: 'lucideTriangleAlert', error: 'lucideCircleAlert' } as const;

@Component({
  selector: 'app-toast-container',
  imports: [NgIcon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="toast toast-top toast-end z-[100]" aria-live="polite">
      @for (t of toasts.toasts(); track t.id) {
        <div class="alert alert-soft shadow-sm" [class]="'alert-' + t.kind" role="status">
          <ng-icon [name]="icons[t.kind]" size="18" aria-hidden="true" />
          <span>{{ t.text }}</span>
          <button type="button" class="btn btn-ghost btn-xs btn-circle" aria-label="Cerrar aviso" (click)="toasts.dismiss(t.id)">
            <ng-icon name="lucideX" size="14" aria-hidden="true" />
          </button>
        </div>
      }
    </div>
  `,
})
export class ToastContainerComponent {
  protected readonly toasts = inject(ToastService);
  protected readonly icons = ICON;
}
