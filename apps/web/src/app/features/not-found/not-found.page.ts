import { ChangeDetectionStrategy, Component } from '@angular/core';
import { RouterLink } from '@angular/router';

@Component({
  selector: 'app-not-found-page',
  imports: [RouterLink],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main class="min-h-screen bg-base-200 flex flex-col items-center justify-center gap-3 p-4 text-center">
      <p class="text-6xl font-bold text-primary">404</p>
      <h1 class="text-xl font-semibold">Página no encontrada</h1>
      <p class="opacity-70">La dirección que buscas no existe.</p>
      <a routerLink="/" class="btn btn-primary mt-2">Ir al inicio</a>
    </main>
  `,
})
export class NotFoundPage {}
