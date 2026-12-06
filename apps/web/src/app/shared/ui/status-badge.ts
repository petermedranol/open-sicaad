import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';
import { NgIcon } from '@ng-icons/core';

export type StatusKind = 'active' | 'inactive' | 'pending';

const MAP: Record<StatusKind, { label: string; icon: string; cls: string }> = {
  active: { label: 'Activo', icon: 'lucideCircleCheck', cls: 'badge-soft badge-success' },
  inactive: { label: 'Inactivo', icon: 'lucideCircleOff', cls: 'badge-ghost border border-line' },
  pending: { label: 'Pendiente', icon: 'lucideClock', cls: 'badge-soft badge-warning' },
};

/** Estado siempre con ícono + texto (nunca solo color). */
@Component({
  selector: 'app-status-badge',
  imports: [NgIcon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <span class="badge badge-sm gap-1" [class]="cfg().cls" [attr.data-status]="status()">
      <ng-icon [name]="cfg().icon" size="12" aria-hidden="true" />
      {{ text() }}
    </span>
  `,
})
export class StatusBadgeComponent {
  readonly status = input.required<StatusKind>();
  /** Texto alterno (p. ej. "Invitado"); por defecto el del estado. */
  readonly label = input<string | null>(null);
  protected readonly cfg = computed(() => MAP[this.status()]);
  protected readonly text = computed(() => this.label() ?? this.cfg().label);
}
