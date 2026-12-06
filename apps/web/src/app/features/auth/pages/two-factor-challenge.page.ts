import { HttpErrorResponse } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { NgIcon } from '@ng-icons/core';
import { ApiError } from '../../../core/models/api';
import { AuthService, safeReturnUrl } from '../../../core/services/auth.service';
import { OtpInputComponent } from '../../../shared/ui/otp-input';

@Component({
  selector: 'app-two-factor-challenge-page',
  imports: [RouterLink, NgIcon, OtpInputComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="text-xl font-semibold mb-1">Verificación en dos pasos</h1>
    <p class="text-sm opacity-70 mb-5">
      @if (useRecovery()) { Ingresa uno de tus códigos de respaldo. } @else { Ingresa el código de 6 dígitos de tu app de autenticación. }
    </p>
    @if (error()) {
      <div class="alert alert-soft alert-error mb-4" role="alert" data-testid="challenge-error">
        <ng-icon name="lucideCircleAlert" size="18" aria-hidden="true" /><span>{{ error() }}</span>
      </div>
    }
    <form class="flex flex-col gap-4" (submit)="submit($event)">
      @if (useRecovery()) {
        <div>
          <label for="recovery" class="label text-sm font-medium">Código de respaldo</label>
          <input id="recovery" class="input input-bordered w-full" autocomplete="off" [value]="recovery()" (input)="recovery.set($any($event.target).value)" />
        </div>
      } @else {
        <app-otp-input [(value)]="code" />
      }
      <button type="submit" class="btn btn-primary w-full" [disabled]="busy()">
        @if (busy()) { <span class="loading loading-spinner loading-xs"></span> }
        Verificar
      </button>
      <button type="button" class="link link-primary text-sm" (click)="toggle()">
        {{ useRecovery() ? 'Usar código de mi app' : 'Usar un código de respaldo' }}
      </button>
      <a routerLink="/login" class="link text-sm text-center opacity-70">Volver al inicio de sesión</a>
    </form>
  `,
})
export class TwoFactorChallengePage {
  private readonly auth = inject(AuthService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);

  protected readonly code = signal('');
  protected readonly recovery = signal('');
  protected readonly useRecovery = signal(false);
  protected readonly busy = signal(false);
  protected readonly error = signal('');

  protected toggle(): void {
    this.useRecovery.update((v) => !v);
    this.error.set('');
  }

  protected async submit(ev: Event): Promise<void> {
    ev.preventDefault();
    if (this.busy()) return;
    const input = this.useRecovery() ? { recovery_code: this.recovery().trim() } : { code: this.code() };
    const value = this.useRecovery() ? input.recovery_code : input.code;
    if (!value || (!this.useRecovery() && value.length !== 6)) {
      this.error.set(this.useRecovery() ? 'Ingresa tu código de respaldo.' : 'Ingresa los 6 dígitos del código.');
      return;
    }
    this.busy.set(true);
    this.error.set('');
    try {
      await this.auth.submitChallenge(input);
      await this.router.navigateByUrl(safeReturnUrl(this.route.snapshot.queryParamMap.get('returnUrl')) ?? '/');
    } catch (err) {
      if (err instanceof HttpErrorResponse && err.status === 410) {
        // challenge_expired: volver al login con aviso
        this.auth.challengePending.set(false);
        await this.router.navigate(['/login'], { queryParams: { reason: 'challenge_expired' } });
        return;
      }
      this.code.set('');
      const body = (err instanceof HttpErrorResponse ? err.error : {}) as ApiError;
      this.error.set(err instanceof HttpErrorResponse && err.status === 422 ? (body.message ?? 'Código inválido') : 'No se pudo verificar. Intenta de nuevo.');
    } finally {
      this.busy.set(false);
    }
  }
}
