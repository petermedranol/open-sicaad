import { Clipboard } from '@angular/cdk/clipboard';
import { HttpErrorResponse } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, OnInit, computed, inject, signal } from '@angular/core';
import { DomSanitizer, SafeUrl } from '@angular/platform-browser';
import { NgIcon } from '@ng-icons/core';
import { ActiveSession, ApiError } from '../../../core/models/api';
import { AuthService } from '../../../core/services/auth.service';
import { SecurityService, isPasswordConfirmationRequired } from '../../../core/services/security.service';
import { ToastService } from '../../../core/services/toast.service';
import { ConfirmDialogComponent } from '../../../shared/ui/confirm-dialog';
import { LoadingComponent } from '../../../shared/ui/loading';
import { OtpInputComponent } from '../../../shared/ui/otp-input';
import { fullDateTime, relativeTime } from '../../../shared/ui/relative-time';
import { PasswordInputComponent } from '../../../shared/ui/password-input';

type Modal = 'confirm-password' | 'regenerate' | 'disable' | 'revoke-others' | null;

@Component({
  selector: 'app-security-page',
  imports: [NgIcon, ConfirmDialogComponent, LoadingComponent, OtpInputComponent, PasswordInputComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="text-2xl font-semibold mb-4">Seguridad</h1>

    @if (enrollmentRequired()) {
      <div class="alert alert-soft alert-warning mb-4" role="alert" data-testid="enroll-notice">
        <ng-icon name="lucideTriangleAlert" size="18" aria-hidden="true" />
        <span>Tu cuenta requiere verificación en dos pasos. Actívala para continuar usando el sistema.</span>
      </div>
    }

    <div class="grid gap-4 xl:grid-cols-2">
      <!-- Contraseña -->
      <section class="surface-card p-5" aria-labelledby="pw-title">
        <h2 id="pw-title" class="font-medium mb-3 flex items-center gap-2"><ng-icon name="lucideKeyRound" size="18" aria-hidden="true" /> Cambiar contraseña</h2>
        <form class="flex flex-col gap-3" (submit)="changePassword($event)" novalidate>
          <div><label for="cur-pw" class="label text-sm">Contraseña actual</label><app-password-input inputId="cur-pw" [(value)]="curPw" /></div>
          <div><label for="new-pw" class="label text-sm">Contraseña nueva</label><app-password-input inputId="new-pw" [(value)]="newPw" autocomplete="new-password" [meter]="true" /></div>
          <div><label for="conf-pw" class="label text-sm">Confirmar contraseña nueva</label><app-password-input inputId="conf-pw" [(value)]="confPw" autocomplete="new-password" /></div>
          @if (pwError()) { <p class="text-error text-sm" role="alert">{{ pwError() }}</p> }
          <button type="submit" class="btn btn-primary self-start" [disabled]="pwBusy()">Cambiar contraseña</button>
        </form>
      </section>

      <!-- 2FA -->
      <section class="surface-card p-5" aria-labelledby="tf-title">
        <h2 id="tf-title" class="font-medium mb-3 flex items-center gap-2"><ng-icon name="lucideSmartphone" size="18" aria-hidden="true" /> Verificación en dos pasos</h2>

        @if (recoveryCodes(); as codes) {
          <div class="alert alert-soft alert-warning mb-3" role="alert">
            <ng-icon name="lucideTriangleAlert" size="18" aria-hidden="true" />
            <span>Guarda estos códigos ahora: <strong>no se volverán a mostrar</strong>. Cada uno sirve una sola vez.</span>
          </div>
          <ul class="grid grid-cols-2 gap-2 font-mono text-sm mb-3" data-testid="recovery-codes">
            @for (c of codes; track c) { <li class="bg-base-200 rounded px-2 py-1">{{ c }}</li> }
          </ul>
          <div class="flex flex-wrap gap-2">
            <button type="button" class="btn btn-sm" (click)="copyCodes(codes)"><ng-icon name="lucideCopy" size="16" aria-hidden="true" /> Copiar</button>
            <button type="button" class="btn btn-sm" (click)="downloadCodes(codes)"><ng-icon name="lucideDownload" size="16" aria-hidden="true" /> Descargar .txt</button>
            <button type="button" class="btn btn-sm btn-primary" (click)="recoveryCodes.set(null)">Ya los guardé</button>
          </div>
        } @else if (setup(); as s) {
          <p class="text-sm mb-3">Escanea el código QR con tu app de autenticación y escribe el código que genere.</p>
          <div class="flex flex-col sm:flex-row gap-4 items-start">
            <img [src]="qrUrl()" alt="Código QR para tu app de autenticación" class="w-44 h-44 bg-white rounded border border-line p-1" />
            <div class="min-w-0">
              <p class="text-xs opacity-70">¿No puedes escanear? Usa esta clave:</p>
              <code class="block break-all text-sm my-1" data-testid="tf-secret">{{ s.secret }}</code>
              <button type="button" class="btn btn-xs" (click)="copy(s.secret)"><ng-icon name="lucideCopy" size="14" aria-hidden="true" /> Copiar clave</button>
            </div>
          </div>
          <form class="mt-4 flex flex-col gap-3" (submit)="confirmTwoFactor($event)">
            <app-otp-input [(value)]="tfCode" />
            @if (tfError()) { <p class="text-error text-sm" role="alert">{{ tfError() }}</p> }
            <div class="flex gap-2">
              <button type="submit" class="btn btn-primary" [disabled]="tfBusy()">Confirmar y activar</button>
              <button type="button" class="btn btn-ghost" (click)="cancelSetup()">Cancelar</button>
            </div>
          </form>
        } @else if (auth.me()?.two_factor?.enabled) {
          <p class="text-sm mb-3 flex items-center gap-2"><ng-icon name="lucideShieldCheck" size="18" class="text-success" aria-hidden="true" /> Activada en tu cuenta.</p>
          <div class="flex flex-wrap gap-2">
            <button type="button" class="btn btn-sm" (click)="openModal('regenerate')"><ng-icon name="lucideRefreshCw" size="16" aria-hidden="true" /> Regenerar códigos de respaldo</button>
            <button type="button" class="btn btn-sm btn-error btn-outline" (click)="openModal('disable')">Deshabilitar</button>
          </div>
        } @else {
          <p class="text-sm mb-3 opacity-80">Agrega una capa extra: además de tu contraseña, pediremos un código de tu app de autenticación.</p>
          <button type="button" class="btn btn-primary btn-sm" (click)="startEnable()" [disabled]="tfBusy()" data-testid="enable-2fa">Activar verificación en dos pasos</button>
        }
      </section>
    </div>

    <!-- Sesiones -->
    <section class="surface-card p-5 mt-4" aria-labelledby="ses-title">
      <div class="flex items-center justify-between mb-3 gap-2 flex-wrap">
        <h2 id="ses-title" class="font-medium flex items-center gap-2"><ng-icon name="lucideMonitor" size="18" aria-hidden="true" /> Sesiones activas</h2>
        <button type="button" class="btn btn-sm btn-outline" (click)="openModal('revoke-others')" [disabled]="sessions().length < 2">Cerrar todas las demás</button>
      </div>
      @if (sessionsLoading()) { <app-loading /> } @else {
        <div class="overflow-x-auto">
          <table class="table table-sm">
            <thead><tr><th>Navegador</th><th>IP</th><th>Última actividad</th><th><span class="sr-only">Acciones</span></th></tr></thead>
            <tbody>
              @for (s of sessions(); track s.id) {
                <tr>
                  <td>{{ s.browser }} @if (s.is_current) { <span class="badge badge-primary badge-soft badge-sm ml-1">Esta sesión</span> }</td>
                  <td>{{ s.ip }}</td>
                  <td><span [attr.title]="fullDate(s.last_activity)">{{ relative(s.last_activity) }}</span></td>
                  <td class="text-right">
                    @if (!s.is_current) { <button type="button" class="btn btn-xs btn-ghost" (click)="revoke(s)">Cerrar</button> }
                  </td>
                </tr>
              }
            </tbody>
          </table>
        </div>
      }
    </section>

    <!-- Modales -->
    @switch (modal()) {
      @case ('confirm-password') {
        <app-confirm-dialog title="Confirma tu contraseña" message="Por seguridad, confirma tu contraseña para continuar." confirmLabel="Confirmar"
          [busy]="modalBusy()" [confirmDisabled]="!mPassword()" (closed)="closeModal()" (confirmed)="submitConfirmPassword()">
          <label for="m-pw" class="label text-sm">Contraseña</label>
          <app-password-input inputId="m-pw" [(value)]="mPassword" />
          @if (modalError()) { <p class="text-error text-sm mt-2" role="alert">{{ modalError() }}</p> }
        </app-confirm-dialog>
      }
      @case ('revoke-others') {
        <app-confirm-dialog title="Cerrar las demás sesiones" message="Se cerrará tu sesión en todos los demás dispositivos. Confirma con tu contraseña." confirmLabel="Cerrar sesiones" [danger]="true"
          [busy]="modalBusy()" [confirmDisabled]="!mPassword()" (closed)="closeModal()" (confirmed)="submitRevokeOthers()">
          <label for="m-pw" class="label text-sm">Contraseña</label>
          <app-password-input inputId="m-pw" [(value)]="mPassword" />
          @if (modalError()) { <p class="text-error text-sm mt-2" role="alert">{{ modalError() }}</p> }
        </app-confirm-dialog>
      }
      @case ('regenerate') {
        <app-confirm-dialog title="Regenerar códigos de respaldo" message="Los códigos anteriores dejarán de funcionar. Ingresa tu contraseña y un código de tu app." confirmLabel="Regenerar"
          [busy]="modalBusy()" [confirmDisabled]="!mPassword() || mCode().length < 6" (closed)="closeModal()" (confirmed)="submitRegenerate()">
          <label for="m-pw" class="label text-sm">Contraseña</label>
          <app-password-input inputId="m-pw" [(value)]="mPassword" />
          <app-otp-input class="block mt-3" [(value)]="mCode" />
          @if (modalError()) { <p class="text-error text-sm mt-2" role="alert">{{ modalError() }}</p> }
        </app-confirm-dialog>
      }
      @case ('disable') {
        <app-confirm-dialog title="Deshabilitar verificación en dos pasos" message="Tu cuenta quedará protegida solo con contraseña. Ingresa tu contraseña y un código de tu app." confirmLabel="Deshabilitar" [danger]="true"
          [busy]="modalBusy()" [confirmDisabled]="!mPassword() || mCode().length < 6" (closed)="closeModal()" (confirmed)="submitDisable()">
          <label for="m-pw" class="label text-sm">Contraseña</label>
          <app-password-input inputId="m-pw" [(value)]="mPassword" />
          <app-otp-input class="block mt-3" [(value)]="mCode" />
          @if (modalError()) { <p class="text-error text-sm mt-2" role="alert">{{ modalError() }}</p> }
        </app-confirm-dialog>
      }
    }
  `,
})
export class SecurityPage implements OnInit {
  protected readonly auth = inject(AuthService);
  private readonly sec = inject(SecurityService);
  private readonly toast = inject(ToastService);
  private readonly clipboard = inject(Clipboard);
  private readonly sanitizer = inject(DomSanitizer);

  // Contraseña
  protected readonly curPw = signal('');
  protected readonly newPw = signal('');
  protected readonly confPw = signal('');
  protected readonly pwBusy = signal(false);
  protected readonly pwError = signal('');

  // 2FA
  protected readonly setup = signal<{ qr_svg: string; secret: string } | null>(null);
  protected readonly recoveryCodes = signal<string[] | null>(null);
  protected readonly tfCode = signal('');
  protected readonly tfBusy = signal(false);
  protected readonly tfError = signal('');
  protected readonly qrUrl = computed<SafeUrl | null>(() => {
    const s = this.setup();
    if (!s) return null;
    // SVG como imagen (no como HTML): no ejecuta scripts aunque el contenido fuera hostil.
    return this.sanitizer.bypassSecurityTrustUrl('data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(s.qr_svg))));
  });
  protected readonly enrollmentRequired = computed(() => {
    const tf = this.auth.me()?.two_factor;
    return !!tf && tf.required && !tf.enabled;
  });

  // Sesiones
  protected readonly relative = relativeTime;
  protected readonly fullDate = fullDateTime;
  protected readonly sessions = signal<ActiveSession[]>([]);
  protected readonly sessionsLoading = signal(true);

  // Modales
  protected readonly modal = signal<Modal>(null);
  protected readonly modalBusy = signal(false);
  protected readonly modalError = signal('');
  protected readonly mPassword = signal('');
  protected readonly mCode = signal('');
  private retry: (() => Promise<void>) | null = null;

  ngOnInit(): void {
    void this.loadSessions();
  }

  private async loadSessions(): Promise<void> {
    this.sessionsLoading.set(true);
    try {
      this.sessions.set(await this.sec.sessions());
    } finally {
      this.sessionsLoading.set(false);
    }
  }

  // --- Cambiar contraseña ---
  protected async changePassword(ev: Event): Promise<void> {
    ev.preventDefault();
    this.pwError.set('');
    if (this.newPw() !== this.confPw()) {
      this.pwError.set('Las contraseñas nuevas no coinciden.');
      return;
    }
    this.pwBusy.set(true);
    try {
      await this.sec.changePassword({ current_password: this.curPw(), password: this.newPw(), password_confirmation: this.confPw() });
      this.curPw.set('');
      this.newPw.set('');
      this.confPw.set('');
      this.toast.success('Contraseña actualizada. Se cerraron tus demás sesiones.');
      void this.loadSessions();
    } catch (err) {
      this.pwError.set(this.messageOf(err, 'No se pudo cambiar la contraseña.'));
    } finally {
      this.pwBusy.set(false);
    }
  }

  // --- 2FA: enrolamiento ---
  protected async startEnable(): Promise<void> {
    this.tfBusy.set(true);
    this.tfError.set('');
    try {
      this.setup.set(await this.sec.enableTwoFactor());
    } catch (err) {
      if (isPasswordConfirmationRequired(err)) {
        this.retry = () => this.startEnable();
        this.openModal('confirm-password');
      } else {
        this.toast.error(this.messageOf(err, 'No se pudo iniciar la activación.'));
      }
    } finally {
      this.tfBusy.set(false);
    }
  }

  protected cancelSetup(): void {
    this.setup.set(null);
    this.tfCode.set('');
  }

  protected async confirmTwoFactor(ev: Event): Promise<void> {
    ev.preventDefault();
    if (this.tfCode().length !== 6) {
      this.tfError.set('Ingresa los 6 dígitos.');
      return;
    }
    this.tfBusy.set(true);
    this.tfError.set('');
    try {
      const res = await this.sec.confirmTwoFactor(this.tfCode());
      this.setup.set(null); // la clave y el QR no se pueden volver a ver
      this.tfCode.set('');
      this.recoveryCodes.set(res.recovery_codes);
    } catch (err) {
      this.tfCode.set('');
      this.tfError.set(this.messageOf(err, 'Código inválido'));
    } finally {
      this.tfBusy.set(false);
    }
  }

  protected copy(text: string): void {
    this.toast.success(this.clipboard.copy(text) ? 'Copiado al portapapeles' : 'No se pudo copiar');
  }

  protected copyCodes(codes: string[]): void {
    this.copy(codes.join('\n'));
  }

  protected downloadCodes(codes: string[]): void {
    const blob = new Blob([`Códigos de respaldo de Open SICAAD\n\n${codes.join('\n')}\n`], { type: 'text/plain' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'open-sicaad-codigos-respaldo.txt';
    a.click();
    URL.revokeObjectURL(url);
  }

  // --- Modales ---
  protected openModal(m: Exclude<Modal, null>): void {
    this.mPassword.set('');
    this.mCode.set('');
    this.modalError.set('');
    this.modal.set(m);
  }

  protected closeModal(): void {
    this.modal.set(null);
    this.retry = null;
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.modalBusy.set(true);
    this.modalError.set('');
    try {
      await action();
    } catch (err) {
      this.mCode.set('');
      this.modalError.set(this.messageOf(err, 'No se pudo completar la acción.'));
    } finally {
      this.modalBusy.set(false);
    }
  }

  protected submitConfirmPassword(): Promise<void> {
    return this.run(async () => {
      await this.sec.confirmPassword(this.mPassword());
      const retry = this.retry;
      this.closeModal();
      await retry?.();
    });
  }

  protected submitRegenerate(): Promise<void> {
    return this.run(async () => {
      const res = await this.sec.regenerateRecoveryCodes(this.mPassword(), this.mCode());
      this.closeModal();
      this.recoveryCodes.set(res.recovery_codes);
    });
  }

  protected submitDisable(): Promise<void> {
    return this.run(async () => {
      await this.sec.disableTwoFactor(this.mPassword(), this.mCode());
      this.closeModal();
      this.toast.success('Verificación en dos pasos deshabilitada.');
      void this.loadSessions();
    });
  }

  protected submitRevokeOthers(): Promise<void> {
    return this.run(async () => {
      await this.sec.revokeOthers(this.mPassword());
      this.closeModal();
      this.toast.success('Se cerraron las demás sesiones.');
      await this.loadSessions();
    });
  }

  protected async revoke(s: ActiveSession): Promise<void> {
    try {
      await this.sec.revokeSession(s.id);
      this.toast.success('Sesión cerrada.');
      await this.loadSessions();
    } catch (err) {
      this.toast.error(this.messageOf(err, 'No se pudo cerrar la sesión.'));
    }
  }

  private messageOf(err: unknown, fallback: string): string {
    if (err instanceof HttpErrorResponse) {
      const body = (err.error ?? {}) as ApiError;
      return body.message ?? body.errors?.['password']?.[0] ?? fallback;
    }
    return fallback;
  }
}
