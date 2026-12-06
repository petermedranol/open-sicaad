import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { ActiveSession, RecoveryCodes, TwoFactorSetup } from '../models/api';
import { ApiConfigService } from './api-config.service';
import { AuthService } from './auth.service';

export const PASSWORD_CONFIRMATION_REQUIRED = 'password_confirmation_required';

export function isPasswordConfirmationRequired(err: unknown): boolean {
  return err instanceof HttpErrorResponse && err.status === 423 && err.error?.code === PASSWORD_CONFIRMATION_REQUIRED;
}

@Injectable({ providedIn: 'root' })
export class SecurityService {
  private readonly http = inject(HttpClient);
  private readonly api = inject(ApiConfigService);
  private readonly auth = inject(AuthService);

  async changePassword(body: { current_password: string; password: string; password_confirmation: string }) {
    await firstValueFrom(this.http.put(this.api.url('/api/me/password'), body));
    this.auth.emitChange('user_changed');
  }

  confirmPassword(password: string) {
    return firstValueFrom(this.http.post(this.api.url('/api/me/confirm-password'), { password }));
  }

  enableTwoFactor() {
    return firstValueFrom(this.http.post<TwoFactorSetup>(this.api.url('/api/me/two-factor/enable'), {}));
  }

  /** Devuelve los códigos de inmediato; el refresco del estado va después y su fallo no los pierde. */
  async confirmTwoFactor(code: string): Promise<RecoveryCodes> {
    const res = await firstValueFrom(this.http.post<RecoveryCodes>(this.api.url('/api/me/two-factor/confirm'), { code }));
    this.auth.loaded.set(false);
    void this.auth.loadMe().catch(() => undefined);
    this.auth.emitChange('user_changed');
    return res;
  }

  async regenerateRecoveryCodes(password: string, code: string): Promise<RecoveryCodes> {
    const res = await firstValueFrom(
      this.http.post<RecoveryCodes>(this.api.url('/api/me/two-factor/recovery-codes'), { password, code }),
    );
    this.auth.emitChange('user_changed');
    return res;
  }

  async disableTwoFactor(password: string, code: string): Promise<void> {
    await firstValueFrom(this.http.delete(this.api.url('/api/me/two-factor'), { body: { password, code } }));
    this.auth.loaded.set(false);
    await this.auth.loadMe();
    this.auth.emitChange('user_changed');
  }

  sessions() {
    return firstValueFrom(this.http.get<ActiveSession[]>(this.api.url('/api/me/sessions')));
  }

  revokeSession(id: string) {
    return firstValueFrom(this.http.delete(this.api.url(`/api/me/sessions/${encodeURIComponent(id)}`)));
  }

  revokeOthers(password: string) {
    return firstValueFrom(this.http.delete(this.api.url('/api/me/sessions'), { body: { password } }));
  }
}
