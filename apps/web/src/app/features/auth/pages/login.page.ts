import { HttpErrorResponse } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, OnInit, inject, signal, viewChild } from '@angular/core';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { NgIcon } from '@ng-icons/core';
import { ApiError } from '../../../core/models/api';
import { ApiConfigService } from '../../../core/services/api-config.service';
import { AuthService, safeReturnUrl } from '../../../core/services/auth.service';
import { CaptchaComponent } from '../../../shared/ui/captcha';
import { PasswordInputComponent } from '../../../shared/ui/password-input';

@Component({
  selector: 'app-login-page',
  imports: [RouterLink, NgIcon, PasswordInputComponent, CaptchaComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="text-xl font-semibold mb-1">Iniciar sesión</h1>
    <p class="text-sm opacity-70 mb-5">Ingresa con tu correo institucional.</p>

    @if (notice()) {
      <div class="alert alert-soft alert-info mb-4" role="status">
        <ng-icon name="lucideInfo" size="18" aria-hidden="true" /><span>{{ notice() }}</span>
      </div>
    }
    @if (error()) {
      <div class="alert alert-soft alert-error mb-4" role="alert" data-testid="login-error">
        <ng-icon name="lucideCircleAlert" size="18" aria-hidden="true" /><span>{{ error() }}</span>
      </div>
    }

    <form class="flex flex-col gap-4" (submit)="submit($event)" novalidate>
      <div>
        <label for="email" class="label gap-2 text-sm font-medium"><ng-icon name="lucideMail" size="16" aria-hidden="true" /> Correo electrónico</label>
        <input id="email" name="email" type="email" class="input input-bordered w-full" autocomplete="username" required
          [value]="email()" (input)="email.set($any($event.target).value)" [attr.aria-invalid]="error() ? 'true' : null" />
      </div>
      <div>
        <label for="password" class="label gap-2 text-sm font-medium"><ng-icon name="lucideLock" size="16" aria-hidden="true" /> Contraseña</label>
        <app-password-input inputId="password" [(value)]="password" autocomplete="current-password" [invalid]="!!error()" />
      </div>

      @if (showCaptcha() && captchaCfg().driver !== 'none' && captchaCfg().site_key) {
        <app-captcha #captcha [driver]="$any(captchaCfg().driver)" [siteKey]="captchaCfg().site_key!" (token)="captchaToken.set($event)" />
      }

      <button type="submit" class="btn btn-primary w-full" [disabled]="busy()">
        @if (busy()) { <span class="loading loading-spinner loading-xs"></span> }
        Iniciar sesión
      </button>
      <a routerLink="/forgot-password" class="link link-primary text-sm text-center">¿Olvidaste tu contraseña?</a>
    </form>
  `,
})
export class LoginPage implements OnInit {
  private readonly auth = inject(AuthService);
  private readonly api = inject(ApiConfigService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);

  protected readonly email = signal('');
  protected readonly password = signal('');
  protected readonly busy = signal(false);
  protected readonly error = signal('');
  protected readonly notice = signal('');
  protected readonly captchaRequired = signal(false);
  protected readonly captchaToken = signal<string | null>(null);
  protected readonly captchaCfg = () => this.api.config().captcha;
  private readonly captcha = viewChild<CaptchaComponent>('captcha');

  protected showCaptcha = () => this.captchaCfg().driver !== 'none' || this.captchaRequired();

  ngOnInit(): void {
    void this.api.loadConfig();
    if (this.route.snapshot.queryParamMap.get('reason') === 'challenge_expired') {
      this.notice.set('El código venció. Inicia sesión de nuevo.');
    }
  }

  protected async submit(ev: Event): Promise<void> {
    ev.preventDefault();
    if (this.busy()) return;
    this.error.set('');
    if (this.showCaptcha() && this.captchaCfg().driver !== 'none' && !this.captchaToken()) {
      this.error.set('Completa la verificación anti-bots.');
      return;
    }
    this.busy.set(true);
    try {
      const res = await this.auth.login(this.email().trim(), this.password(), this.captchaToken());
      const returnUrl = safeReturnUrl(this.route.snapshot.queryParamMap.get('returnUrl'));
      if (res.two_factor_required) {
        await this.router.navigate(['/two-factor-challenge'], returnUrl ? { queryParams: { returnUrl } } : {});
      } else {
        await this.router.navigateByUrl(returnUrl ?? '/');
      }
    } catch (err) {
      this.handleError(err);
    } finally {
      this.busy.set(false);
    }
  }

  private handleError(err: unknown): void {
    this.password.set('');
    this.captchaToken.set(null);
    this.captcha()?.reset();
    if (err instanceof HttpErrorResponse) {
      const body = (err.error ?? {}) as ApiError;
      if (err.status === 422 && body.captcha_required) {
        this.captchaRequired.set(true);
        this.error.set(body.message ?? 'Completa la verificación anti-bots.');
        void this.api.loadConfig();
        return;
      }
      if (err.status === 422 || err.status === 429) {
        this.error.set(body.message ?? (err.status === 429 ? 'Demasiados intentos. Intenta más tarde.' : 'Credenciales inválidas'));
        return;
      }
    }
    this.error.set('No se pudo conectar con el servidor. Intenta de nuevo.');
  }
}
