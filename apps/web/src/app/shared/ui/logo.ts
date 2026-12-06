import { ChangeDetectionStrategy, Component, computed, inject, input } from '@angular/core';
import { ApiConfigService } from '../../core/services/api-config.service';

/**
 * Único punto del logo. Provisional: isotipo + texto "Open SICAAD".
 * Si la API trae branding.logo_url se muestra el logo de la institución (color original).
 */
@Component({
  selector: 'app-logo',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (institutional() && instLogo(); as src) {
      <img [src]="src" [alt]="instName() ?? 'Institución'" [class]="imgClass()" />
    } @else if (variant() === 'powered') {
      <span class="inline-flex items-center gap-1.5 text-xs opacity-70">
        <img src="brand/open-sicaad-mark.png" alt="" class="h-4 w-auto" />
        con tecnología de <strong class="font-semibold">Open SICAAD</strong>
      </span>
    } @else {
      <span class="inline-flex items-center gap-2" [class.flex-col]="variant() === 'stacked'">
        <img src="brand/open-sicaad-mark.png" alt="" [class]="variant() === 'stacked' ? 'h-14 w-auto' : 'h-8 w-auto'" />
        <span [class]="variant() === 'stacked' ? 'text-3xl' : 'text-xl'" class="leading-none tracking-tight">
          <span class="font-normal">Open</span>&ngsp;<span class="font-bold text-primary">SICAAD</span>
        </span>
      </span>
    }
  `,
})
export class LogoComponent {
  /** 'inline' (topbar), 'stacked' (login), 'powered' (pie discreto). */
  readonly variant = input<'inline' | 'stacked' | 'powered'>('inline');
  /** Con true intenta el logo de la institución (si existe). */
  readonly institutional = input(false);

  private readonly cfg = inject(ApiConfigService);
  protected readonly instLogo = computed(() => this.cfg.config().branding?.logo_url ?? null);
  protected readonly instName = computed(() => this.cfg.config().branding?.institution_name ?? null);
  protected readonly imgClass = computed(() => (this.variant() === 'stacked' ? 'h-16 w-auto max-w-64' : 'h-8 w-auto max-w-48'));
}
