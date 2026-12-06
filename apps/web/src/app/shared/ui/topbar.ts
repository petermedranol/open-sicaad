import { ChangeDetectionStrategy, Component, input, output } from '@angular/core';
import { NgIcon } from '@ng-icons/core';
import { MeResponse } from '../../core/models/api';
import { LogoComponent } from './logo';
import { UserMenuComponent } from './user-menu';

@Component({
  selector: 'app-topbar',
  imports: [NgIcon, LogoComponent, UserMenuComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <header class="navbar bg-base-100 border-b border-line min-h-14 px-3 gap-2">
      <button type="button" class="btn btn-ghost btn-square" aria-label="Mostrar u ocultar menú lateral" (click)="toggleSidebar.emit()">
        <ng-icon name="lucideMenu" size="20" aria-hidden="true" />
      </button>
      <div class="flex-1"><app-logo variant="inline" [institutional]="true" /></div>
      <app-user-menu [me]="me()" />
    </header>
  `,
})
export class TopbarComponent {
  readonly me = input.required<MeResponse>();
  readonly toggleSidebar = output<void>();
}
