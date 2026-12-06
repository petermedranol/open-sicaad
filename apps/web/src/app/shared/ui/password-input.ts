import { ChangeDetectionStrategy, Component, computed, input, model } from '@angular/core';
import { NgIcon } from '@ng-icons/core';

/** Puntaje 0-4 aproximado (longitud + variedad); es una ayuda visual, la política la decide el backend. */
export function passwordScore(pw: string, min = 12): number {
  if (!pw) return 0;
  let s = 0;
  if (pw.length >= min) s++;
  if (pw.length >= min + 4) s++;
  if (/[a-z]/.test(pw) && /[A-Z]/.test(pw)) s++;
  if (/\d/.test(pw) && /[^A-Za-z0-9]/.test(pw)) s++;
  if (pw.length < min) s = Math.min(s, 1);
  return s;
}

const LABELS = ['', 'Débil', 'Regular', 'Buena', 'Fuerte'];

@Component({
  selector: 'app-password-input',
  imports: [NgIcon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="relative">
      <input
        [id]="inputId()"
        [type]="visible ? 'text' : 'password'"
        class="input input-bordered w-full pr-11"
        [value]="value()"
        (input)="value.set($any($event.target).value)"
        [attr.autocomplete]="autocomplete()"
        [attr.aria-invalid]="invalid() ? 'true' : null"
        [attr.aria-describedby]="meter() ? inputId() + '-meter' : null"
        [required]="required()"
      />
      <button type="button" class="btn btn-ghost btn-sm btn-circle absolute right-1.5 top-1.5" (click)="visible = !visible"
        [attr.aria-label]="visible ? 'Ocultar contraseña' : 'Mostrar contraseña'" [attr.aria-pressed]="visible">
        <ng-icon [name]="visible ? 'lucideEyeOff' : 'lucideEye'" size="18" aria-hidden="true" />
      </button>
    </div>
    @if (meter() && value()) {
      <div class="mt-1.5" [id]="inputId() + '-meter'">
        <progress class="progress w-full h-1.5" [class]="score() >= 3 ? 'progress-success' : score() === 2 ? 'progress-warning' : 'progress-error'" [value]="score()" max="4"></progress>
        <span class="text-xs opacity-70">Seguridad: {{ label() }} (mínimo {{ min() }} caracteres, letras y números)</span>
      </div>
    }
  `,
})
export class PasswordInputComponent {
  readonly value = model('');
  readonly inputId = input.required<string>();
  readonly autocomplete = input('current-password');
  readonly meter = input(false);
  readonly min = input(12);
  readonly required = input(true);
  readonly invalid = input(false);
  protected visible = false;
  protected readonly score = computed(() => passwordScore(this.value(), this.min()));
  protected readonly label = computed(() => LABELS[this.score()] || 'Muy débil');
}
