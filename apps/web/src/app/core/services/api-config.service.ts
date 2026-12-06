import { HttpClient } from '@angular/common/http';
import { Injectable, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { environment } from '../../../environments/environment';
import { AuthConfig } from '../models/api';

const FALLBACK_CONFIG: AuthConfig = {
  captcha: { driver: 'none', site_key: null },
  password_min: 12,
  branding: null,
};

@Injectable({ providedIn: 'root' })
export class ApiConfigService {
  private readonly http = inject(HttpClient);
  private csrfPromise: Promise<void> | null = null;
  private configPromise: Promise<AuthConfig> | null = null;

  readonly config = signal<AuthConfig>(FALLBACK_CONFIG);

  url(path: string): string {
    return `${environment.apiBase}${path}`;
  }

  /** GET /sanctum/csrf-cookie antes de la primera mutación de cualquier pantalla pública. */
  ensureCsrf(): Promise<void> {
    this.csrfPromise ??= firstValueFrom(this.http.get(this.url('/sanctum/csrf-cookie'), { responseType: 'text' }))
      .then(() => undefined)
      .catch((err) => {
        this.csrfPromise = null;
        throw err;
      });
    return this.csrfPromise;
  }

  /** Tras logout/419 hay que pedir otra cookie CSRF. */
  resetCsrf(): void {
    this.csrfPromise = null;
  }

  loadConfig(): Promise<AuthConfig> {
    this.configPromise ??= firstValueFrom(this.http.get<AuthConfig>(this.url('/api/auth/config')))
      .then((c) => {
        this.config.set(c);
        return c;
      })
      .catch(() => {
        this.configPromise = null;
        return this.config();
      });
    return this.configPromise;
  }
}
