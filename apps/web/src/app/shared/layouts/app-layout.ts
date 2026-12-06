import { ChangeDetectionStrategy, Component, computed, effect, inject, untracked } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { AuthService } from '../../core/services/auth.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { SidebarMenuComponent } from '../ui/sidebar-menu';
import { TopbarComponent } from '../ui/topbar';
import { LoadingComponent } from '../ui/loading';

/** Sidebar + topbar + contenido a todo el ancho. */
@Component({
  selector: 'app-app-layout',
  imports: [RouterOutlet, SidebarMenuComponent, TopbarComponent, LoadingComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (auth.me(); as me) {
      <div class="min-h-screen flex flex-col bg-base-200">
        <app-topbar [me]="me" (toggleSidebar)="toggleCollapsed()" />
        <div class="flex flex-1 min-h-0">
          <aside class="bg-base-100 border-r border-line shrink-0 transition-[width]" [class]="collapsed() ? 'w-16' : 'w-60'" aria-label="Barra lateral">
            @if (auth.menusLoaded()) {
              <app-sidebar-menu [nodes]="auth.menus()" [collapsed]="collapsed()" />
            } @else {
              <div class="p-3"><app-loading label="" /></div>
            }
          </aside>
          <main class="flex-1 min-w-0 p-4 sm:p-6"><router-outlet /></main>
        </div>
      </div>
    }
  `,
})
export class AppLayoutComponent {
  protected readonly auth = inject(AuthService);
  private readonly prefs = inject(PreferencesService);
  /** Persistido (clave `sidebar.collapsed`): ya hidratado cuando el layout se pinta. */
  protected readonly collapsed = computed(() => this.prefs.get<boolean>('sidebar.collapsed', false));

  protected toggleCollapsed(): void {
    this.prefs.set('sidebar.collapsed', !this.collapsed());
  }

  constructor() {
    // Carga (o recarga tras user_changed) el árbol de menús cuando hay sesión y no hay menús.
    effect(() => {
      if (this.auth.me() && !this.auth.menusLoaded()) {
        untracked(() => void this.auth.loadMenus().catch(() => undefined));
      }
    });
  }
}
