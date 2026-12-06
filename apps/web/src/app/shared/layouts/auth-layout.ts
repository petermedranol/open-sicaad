import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { ApiConfigService } from '../../core/services/api-config.service';
import { LogoComponent } from '../ui/logo';

/** Login y afines: card centrada sobre base-200, logo arriba. */
@Component({
  selector: 'app-auth-layout',
  imports: [RouterOutlet, LogoComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main class="min-h-screen bg-base-200 flex flex-col items-center justify-center p-4 gap-6">
      <app-logo variant="stacked" [institutional]="true" />
      <div class="surface-card w-full max-w-md p-6 sm:p-8">
        <router-outlet />
      </div>
      @if (hasInstitution()) { <app-logo variant="powered" /> }
    </main>
  `,
})
export class AuthLayoutComponent {
  private readonly cfg = inject(ApiConfigService);
  protected hasInstitution(): boolean {
    return !!this.cfg.config().branding?.logo_url;
  }
}
