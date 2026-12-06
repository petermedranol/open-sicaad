import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { AuthService } from '../../core/services/auth.service';

@Component({
  selector: 'app-dashboard-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="text-2xl font-semibold mb-4">Inicio</h1>
    <section class="surface-card p-6" aria-labelledby="welcome">
      <h2 id="welcome" class="text-lg font-medium" data-testid="welcome">Bienvenido, {{ auth.user()?.name }}</h2>
      <p class="text-sm opacity-70 mt-1">
        @if (institution()) { {{ institution() }} · }
        @if (campus()) { {{ campus() }} · }
        {{ level() }}
      </p>
      <p class="text-sm mt-4 opacity-80">Aún no hay módulos configurados. Aquí aparecerá tu actividad.</p>
    </section>
  `,
})
export class DashboardPage {
  protected readonly auth = inject(AuthService);
  protected readonly institution = computed(() => this.auth.me()?.institution?.name ?? '');
  protected readonly campus = computed(() => this.auth.me()?.campus?.name ?? '');
  protected readonly level = computed(() => {
    return this.auth.me()?.max_level?.name ?? '';
  });
}
