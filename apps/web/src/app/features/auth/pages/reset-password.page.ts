import { HttpErrorResponse } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { NgIcon } from '@ng-icons/core';
import { ApiError } from '../../../core/models/api';
import { ApiConfigService } from '../../../core/services/api-config.service';
import { AuthService } from '../../../core/services/auth.service';
import { ResetParamsService } from '../../../core/services/reset-params.service';
import { ToastService } from '../../../core/services/toast.service';
import { PasswordInputComponent } from '../../../shared/ui/password-input';

@Component({
  selector: 'app-reset-password-page',
  imports: [RouterLink, NgIcon, PasswordInputComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="text-xl font-semibold mb-1">{{ invitation ? 'Crea tu contraseña' : 'Nueva contraseña' }}</h1>
    @if (!hasParams) {
      <div class="alert alert-soft alert-error my-4" role="alert"><ng-icon name="lucideCircleAlert" size="18" aria-hidden="true" /><span>{{ invitation ? 'Invitación inválida o vencida. Pide que te la reenvíen.' : 'Enlace inválido o vencido.' }}</span></div>
      <a [routerLink]="invitation ? '/login' : '/forgot-password'" class="link link-primary text-sm">{{ invitation ? 'Ir al inicio de sesión' : 'Solicitar un enlace nuevo' }}</a>
    } @else {
      <p class="text-sm opacity-70 mb-5">Para <strong>{{ email }}</strong></p>
      @if (error()) {
        <div class="alert alert-soft alert-error mb-4" role="alert"><ng-icon name="lucideCircleAlert" size="18" aria-hidden="true" /><span>{{ error() }}</span></div>
      }
      <form class="flex flex-col gap-4" (submit)="submit($event)" novalidate>
        <div>
          <label for="new-password" class="label text-sm font-medium">Contraseña nueva</label>
          <app-password-input inputId="new-password" [(value)]="password" autocomplete="new-password" [meter]="true" [min]="cfg.config().password_min" />
        </div>
        <div>
          <label for="confirm-password" class="label text-sm font-medium">Confirmar contraseña</label>
          <app-password-input inputId="confirm-password" [(value)]="confirmation" autocomplete="new-password" />
        </div>
        <button type="submit" class="btn btn-primary w-full" [disabled]="busy()">
          @if (busy()) { <span class="loading loading-spinner loading-xs"></span> }
          {{ invitation ? 'Crear contraseña' : 'Restablecer contraseña' }}
        </button>
      </form>
    }
  `,
})
export class ResetPasswordPage {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly toast = inject(ToastService);
  private readonly params = inject(ResetParamsService);
  /** Misma pantalla para /accept-invitation (data.mode = 'invitation'): cambian textos y endpoint. */
  protected readonly invitation = inject(ActivatedRoute).snapshot.data['mode'] === 'invitation';
  protected readonly cfg = inject(ApiConfigService);

  // token y email viven solo en memoria (ya fueron quitados de la URL en el inicializador).
  private readonly token = this.params.token;
  protected readonly email = this.params.email;
  protected readonly hasParams = !!(this.token && this.email);

  protected readonly password = signal('');
  protected readonly confirmation = signal('');
  protected readonly busy = signal(false);
  protected readonly error = signal('');

  protected async submit(ev: Event): Promise<void> {
    ev.preventDefault();
    if (this.busy() || !this.token || !this.email) return;
    if (this.password() !== this.confirmation()) {
      this.error.set('Las contraseñas no coinciden.');
      return;
    }
    this.busy.set(true);
    this.error.set('');
    try {
      const payload = {
        token: this.token,
        email: this.email,
        password: this.password(),
        password_confirmation: this.confirmation(),
      };
      const res = this.invitation ? await this.auth.acceptInvitation(payload) : await this.auth.resetPassword(payload);
      this.params.clear();
      // Si había otra sesión abierta en esta pestaña, se vuelve a verificar con el servidor.
      this.auth.clearState();
      this.auth.loaded.set(false);
      this.toast.success(res.message || (this.invitation ? 'Contraseña creada. Inicia sesión.' : 'Contraseña actualizada. Inicia sesión.'));
      await this.router.navigate(['/login']);
    } catch (err) {
      const body = (err instanceof HttpErrorResponse ? err.error : {}) as ApiError;
      this.error.set(err instanceof HttpErrorResponse && err.status === 422 ? (body.message ?? (this.invitation ? 'Invitación inválida o vencida' : 'Enlace inválido o vencido')) : 'No se pudo restablecer. Intenta de nuevo.');
    } finally {
      this.busy.set(false);
    }
  }
}
