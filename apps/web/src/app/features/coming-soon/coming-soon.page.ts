import { ChangeDetectionStrategy, Component } from '@angular/core';
import { RouterLink } from '@angular/router';
import { NgIcon } from '@ng-icons/core';

/**
 * Página para menús que el backend ya declara y el front aún no implementa (accesos, instituciones…).
 * Decisión: el ítem se muestra y lleva aquí (en vez de ocultarse), para que la estructura del menú sea la real.
 */
@Component({
  selector: 'app-coming-soon-page',
  imports: [RouterLink, NgIcon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <section class="surface-card mx-auto mt-10 max-w-lg p-8 text-center" data-testid="coming-soon">
      <ng-icon name="lucideClock" size="32" class="text-primary" aria-hidden="true" />
      <h1 class="mt-3 text-xl font-semibold">Próximamente</h1>
      <p class="mt-1 text-sm opacity-70">Esta sección aún no está disponible. La estamos preparando.</p>
      <a routerLink="/" class="btn btn-primary btn-sm mt-4">Ir al inicio</a>
    </section>
  `,
})
export class ComingSoonPage {}
