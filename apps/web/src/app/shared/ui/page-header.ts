import { ChangeDetectionStrategy, Component, input } from '@angular/core';

/** Cabecera de página a todo el ancho. Acciones por proyección: `<div actions>…</div>`. */
@Component({
  selector: 'app-page-header',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <header class="mb-4 flex flex-wrap items-start justify-between gap-3">
      <div class="min-w-0">
        <h1 class="text-2xl font-semibold">{{ title() }}</h1>
        @if (description()) {
          <p class="mt-1 text-sm opacity-70">{{ description() }}</p>
        }
      </div>
      <div class="flex flex-wrap items-center gap-2"><ng-content select="[actions]" /></div>
    </header>
  `,
})
export class PageHeaderComponent {
  readonly title = input.required<string>();
  readonly description = input('');
}
