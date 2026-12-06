import { ChangeDetectionStrategy, Component, inject, input } from '@angular/core';
import { RouterLink } from '@angular/router';
import { NgIcon } from '@ng-icons/core';
import { MeResponse } from '../../core/models/api';
import { AuthService } from '../../core/services/auth.service';
import { ThemeService } from '../../core/services/theme.service';

@Component({
  selector: 'app-user-menu',
  imports: [RouterLink, NgIcon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="dropdown dropdown-end">
      <button type="button" class="btn btn-ghost gap-2 normal-case" aria-haspopup="menu" aria-label="Menú de usuario" id="user-menu-button">
        <span class="avatar avatar-placeholder">
          <span class="bg-primary text-primary-content w-8 rounded-full text-sm">{{ initials() }}</span>
        </span>
        <span class="hidden sm:flex flex-col items-start leading-tight text-left">
          <span class="text-sm font-medium" data-testid="user-name">{{ me().user.name }}</span>
          @if (me().campus; as campus) { <span class="text-xs opacity-70" data-testid="campus-name">{{ campus.name }}</span> }
        </span>
        <ng-icon name="lucideChevronDown" size="14" aria-hidden="true" />
      </button>
      <ul tabindex="0" role="menu" class="dropdown-content menu surface-card z-50 mt-2 w-60 p-2" aria-labelledby="user-menu-button">
        <li class="menu-title normal-case">{{ me().user.email }}</li>
        <li role="none"><a role="menuitem" routerLink="/settings/security"><ng-icon name="lucideShieldCheck" size="18" aria-hidden="true" /> Seguridad</a></li>
        <li role="none">
          <button type="button" role="menuitem" (click)="theme.toggle()" data-testid="toggle-theme">
            <ng-icon [name]="theme.isDark() ? 'lucideSun' : 'lucideMoon'" size="18" aria-hidden="true" />
            {{ theme.isDark() ? 'Tema claro' : 'Tema oscuro' }}
          </button>
        </li>
        <li role="none"><button type="button" role="menuitem" (click)="logout()" data-testid="logout"><ng-icon name="lucideLogOut" size="18" aria-hidden="true" /> Cerrar sesión</button></li>
      </ul>
    </div>
  `,
})
export class UserMenuComponent {
  readonly me = input.required<MeResponse>();
  protected readonly theme = inject(ThemeService);
  private readonly auth = inject(AuthService);

  protected initials(): string {
    return this.me().user.name.split(/\s+/).filter(Boolean).slice(0, 2).map((p) => p[0]?.toUpperCase()).join('');
  }

  protected logout(): void {
    (document.activeElement as HTMLElement | null)?.blur();
    void this.auth.logout();
  }
}
