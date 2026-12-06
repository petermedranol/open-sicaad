import { HttpErrorResponse } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, OnInit, inject, signal, viewChild } from '@angular/core';
import { RouterLink } from '@angular/router';
import { NgIcon } from '@ng-icons/core';
import { ApiError } from '../../../core/models/api';
import { ApiConfigService } from '../../../core/services/api-config.service';
import { AuthService } from '../../../core/services/auth.service';
import { CaptchaComponent } from '../../../shared/ui/captcha';

@Component({
  selector: 'app-forgot-password-page',
  imports: [RouterLink, NgIcon, CaptchaComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="text-xl font-semibold mb-1">Recuperar contraseña</h1>
    <p class="text-sm opacity-70 mb-5">Te enviaremos un enlace si el correo está registrado.</p>
    @if (sent()) {
      <div class="alert alert-soft alert-success mb-4" role="status" data-testid="forgot-sent">
        <ng-icon name="lucideCircleCheck" size="18" aria-hidden="true" /><span>{{ sent() }}</span>
      </div>
    }
    @if (error()) {
      <div class="alert alert-soft alert-error mb-4" role="alert"><ng-icon name="lucideCircleAlert" size="18" aria-hidden="true" /><span>{{ error() }}</span></div>
    }
    <form class="flex flex-col gap-4" (submit)="submit($event)" novalidate>
      <div>
        <label for="email" class="label gap-2 text-sm font-medium"><ng-icon name="lucideMail" size="16" aria-hidden="true" /> Correo electrónico</label>
        <input id="email" type="email" class="input input-bordered w-full" autocomplete="username" required [value]="email()" (input)="email.set($any($event.target).value)" />
      </div>
      @if (cfg.config().captcha.driver !== 'none' && cfg.config().captcha.site_key) {
        <app-captcha #captcha [driver]="$any(cfg.config().captcha.driver)" [siteKey]="cfg.config().captcha.site_key!" (token)="captchaToken.set($event)" />
      }
      <button type="submit" class="btn btn-primary w-full" [disabled]="busy()">
        @if (busy()) { <span class="loading loading-spinner loading-xs"></span> }
        Enviar enlace
      </button>
      <a routerLink="/login" class="link link-primary text-sm text-center">Volver al inicio de sesión</a>
    </form>
  `,
})
export class ForgotPasswordPage implements OnInit {
  private readonly auth = inject(AuthService);
  protected readonly cfg = inject(ApiConfigService);
  protected readonly email = signal('');
  protected readonly busy = signal(false);
  protected readonly sent = signal('');
  protected readonly error = signal('');
  protected readonly captchaToken = signal<string | null>(null);
  private readonly captcha = viewChild<CaptchaComponent>('captcha');

  ngOnInit(): void {
    void this.cfg.loadConfig();
  }

  protected async submit(ev: Event): Promise<void> {
    ev.preventDefault();
    if (this.busy() || !this.email().trim()) return;
    if (this.cfg.config().captcha.driver !== 'none' && !this.captchaToken()) {
      this.error.set('Completa la verificación anti-bots.');
      return;
    }
    this.busy.set(true);
    this.error.set('');
    try {
      const res = await this.auth.forgotPassword(this.email().trim(), this.captchaToken());
      this.sent.set(res.message);
    } catch (err) {
      const body = (err instanceof HttpErrorResponse ? err.error : {}) as ApiError;
      this.error.set(body.message ?? (err instanceof HttpErrorResponse && err.status === 429 ? 'Demasiados intentos. Intenta más tarde.' : 'No se pudo enviar. Intenta de nuevo.'));
    } finally {
      this.captcha()?.reset();
      this.busy.set(false);
    }
  }
}
