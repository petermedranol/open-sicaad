import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { NgIcon } from '@ng-icons/core';

@Component({
  selector: 'app-loading',
  imports: [NgIcon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <span class="inline-flex items-center gap-2 text-sm opacity-80" role="status">
      <ng-icon name="lucideLoaderCircle" class="animate-spin" size="18" aria-hidden="true" />
      {{ label() }}
    </span>
  `,
})
export class LoadingComponent {
  readonly label = input('Cargando…');
}
