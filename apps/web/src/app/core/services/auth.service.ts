import { HttpClient, HttpContext, HttpContextToken, HttpErrorResponse } from '@angular/common/http';
import { DestroyRef, Injectable, InjectionToken, computed, inject, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { Router } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { ApiMessage, LoginResponse, MeResponse, MenuNode, User } from '../models/api';
import { ApiConfigService } from './api-config.service';
import { AuthEvent, AuthSyncService } from './auth-sync.service';
import { PreferencesService } from './preferences.service';
import { ToastService } from './toast.service';

/** Peticiones cuyo 401 no debe disparar el flujo de "sesión expirada". */
export const SKIP_SESSION_EXPIRED = new HttpContextToken<boolean>(() => false);
const QUIET = () => new HttpContext().set(SKIP_SESSION_EXPIRED, true);

/** Recarga completa de la app (inyectable para poder probarla). */
export const RELOAD_APP = new InjectionToken<() => void>('RELOAD_APP', { providedIn: 'root', factory: () => () => location.reload() });

/** Solo rutas internas (evita open redirect). */
export function safeReturnUrl(url: string | null | undefined): string | null {
  if (!url || !url.startsWith('/') || url.startsWith('//') || url.startsWith('/\\')) return null;
  return url;
}

@Injectable({ providedIn: 'root' })
export class AuthService {
  private readonly http = inject(HttpClient);
  private readonly api = inject(ApiConfigService);
  private readonly sync = inject(AuthSyncService);
  private readonly router = inject(Router);
  private readonly toast = inject(ToastService);
  private readonly reloadApp = inject(RELOAD_APP);
  private readonly prefs = inject(PreferencesService);
  /** Generación de sesión: sube en logout/logged_out; las respuestas de /api/me anteriores se descartan. */
  private epoch = 0;

  readonly me = signal<MeResponse | null>(null);
  readonly menus = signal<MenuNode[]>([]);
  readonly menusLoaded = signal(false);
  readonly loaded = signal(false);
  /** Hay un desafío 2FA pendiente (el login respondió two_factor_required). */
  readonly challengePending = signal(false);

  readonly user = computed<User | null>(() => this.me()?.user ?? null);
  readonly isAuthenticated = computed(() => this.me() !== null);

  private loading: Promise<MeResponse | null> | null = null;

  constructor() {
    this.sync.events$.pipe(takeUntilDestroyed(inject(DestroyRef))).subscribe((ev) => void this.handleRemoteEvent(ev));
  }

  // --- Carga de estado ---------------------------------------------------

  ensureLoaded(): Promise<MeResponse | null> {
    if (this.loaded()) return Promise.resolve(this.me());
    return this.loadMe();
  }

  /** GET /api/me; 401 deja el estado vacío. Una respuesta iniciada antes de un logout (epoch) se descarta. */
  loadMe(): Promise<MeResponse | null> {
    if (this.loading) return this.loading;
    const epoch = this.epoch;
    const p: Promise<MeResponse | null> = firstValueFrom(this.http.get<MeResponse>(this.api.url('/api/me'), { context: QUIET() }))
      .then(async (me) => {
        if (epoch !== this.epoch) return this.me();
        await this.prefs.hydrate(me.user.id); // antes de pintar el shell
        if (epoch !== this.epoch) return this.me();
        this.me.set(me);
        this.loaded.set(true);
        return me;
      })
      .catch((err: unknown) => {
        if (epoch !== this.epoch) return this.me();
        if (err instanceof HttpErrorResponse && (err.status === 401 || err.status === 403 || err.status === 419)) {
          this.clearState();
          this.loaded.set(true);
          return null;
        }
        throw err;
      })
      .finally(() => {
        if (this.loading === p) this.loading = null;
      });
    this.loading = p;
    return p;
  }

  /** Invalida cualquier /api/me en vuelo. */
  private bumpEpoch(): void {
    this.epoch++;
    this.loading = null;
  }

  async loadMenus(): Promise<void> {
    this.menus.set(await firstValueFrom(this.http.get<MenuNode[]>(this.api.url('/api/me/menus'))));
    this.menusLoaded.set(true);
  }

  /** Limpia estado en memoria (signals y caches de servicios). */
  clearState(): void {
    this.me.set(null);
    this.menus.set([]);
    this.menusLoaded.set(false);
    this.challengePending.set(false);
    this.prefs.reset();
    this.api.resetCsrf();
  }

  // --- Acciones públicas -------------------------------------------------

  async login(email: string, password: string, captchaToken?: string | null): Promise<LoginResponse> {
    await this.api.ensureCsrf();
    const body: Record<string, string> = { email, password };
    if (captchaToken) body['captcha_token'] = captchaToken;
    const res = await firstValueFrom(this.http.post<LoginResponse>(this.api.url('/api/auth/login'), body));
    if (res.two_factor_required) {
      this.challengePending.set(true);
    } else {
      await this.completeLogin();
    }
    return res;
  }

  async submitChallenge(input: { code?: string; recovery_code?: string }): Promise<void> {
    await this.api.ensureCsrf();
    await firstValueFrom(this.http.post<{ user: User }>(this.api.url('/api/auth/two-factor-challenge'), input));
    this.challengePending.set(false);
    await this.completeLogin();
  }

  private async completeLogin(): Promise<void> {
    this.loaded.set(false);
    const me = await this.loadMe();
    this.emitChange('logged_in', me?.user.id);
  }

  /** Cierra sesión. Solo si el servidor confirma se limpia y se avisa a las demás pestañas. */
  async logout(): Promise<boolean> {
    const userId = this.user()?.id;
    await this.prefs.flushForLogout(); // PUT de preferencias antes del POST (timeout ~2 s, no bloquea)
    try {
      await this.api.ensureCsrf();
      await firstValueFrom(this.http.post(this.api.url('/api/auth/logout'), {}, { context: QUIET() }));
    } catch (err) {
      // 401/419: el servidor ya no reconoce la sesión; para el usuario equivale a haber salido.
      if (!(err instanceof HttpErrorResponse && (err.status === 401 || err.status === 419))) {
        this.toast.error('No se pudo cerrar la sesión. Intenta de nuevo.');
        return false;
      }
    }
    this.bumpEpoch();
    this.clearState();
    this.loaded.set(true);
    this.sync.emit('logged_out', userId);
    await this.router.navigate(['/login']);
    return true;
  }

  async forgotPassword(email: string, captchaToken?: string | null): Promise<ApiMessage> {
    await this.api.ensureCsrf();
    const body: Record<string, string> = { email };
    if (captchaToken) body['captcha_token'] = captchaToken;
    return firstValueFrom(this.http.post<ApiMessage>(this.api.url('/api/auth/forgot-password'), body));
  }

  async resetPassword(body: {
    token: string;
    email: string;
    password: string;
    password_confirmation: string;
  }): Promise<ApiMessage> {
    await this.api.ensureCsrf();
    return firstValueFrom(this.http.post<ApiMessage>(this.api.url('/api/auth/reset-password'), body));
  }

  /** Público: la persona invitada define su contraseña (mismo contrato que el reset). */
  async acceptInvitation(body: { token: string; email: string; password: string; password_confirmation: string }): Promise<ApiMessage> {
    await this.api.ensureCsrf();
    return firstValueFrom(this.http.post<ApiMessage>(this.api.url('/api/auth/accept-invitation'), body));
  }

  // --- Emisión (único punto, junto con el interceptor de sesión expirada) --

  /** Avisa a otras pestañas; también para 2FA enrolado, contraseña cambiada, cambio de plantel. */
  emitChange(type: 'logged_in' | 'user_changed', userId?: number): void {
    this.sync.emit(type, userId ?? this.user()?.id);
  }

  /** Lo usa el interceptor cuando el servidor responde 401/419 con sesión previa. */
  sessionExpired(returnUrl: string): void {
    const userId = this.user()?.id;
    this.bumpEpoch();
    this.clearState();
    this.loaded.set(true);
    this.sync.emit('session_expired', userId);
    this.toast.error('Tu sesión expiró. Inicia sesión de nuevo.');
    const safe = safeReturnUrl(returnUrl);
    void this.router.navigate(['/login'], safe && safe !== '/' ? { queryParams: { returnUrl: safe } } : {});
  }

  // --- Recepción desde otras pestañas -------------------------------------

  /** El mensaje solo avisa: se re-verifica con /api/me y se actúa según el servidor. */
  async handleRemoteEvent(ev: AuthEvent): Promise<void> {
    const previous = this.user();
    const wasLoaded = this.loaded();
    if (ev.type === 'logged_out' || ev.type === 'session_expired') this.bumpEpoch();
    let me: MeResponse | null;
    try {
      this.loaded.set(false);
      me = await this.loadMe();
    } catch {
      this.loaded.set(wasLoaded);
      return;
    }

    if (!me) {
      // Sin sesión según el servidor.
      const onPublic = this.isPublicUrl(this.router.url);
      if ((ev.type === 'logged_out' || ev.type === 'session_expired') && !onPublic) {
        this.toast.info('Tu sesión se cerró en otra pestaña');
        await this.router.navigate(['/login']);
      }
      return;
    }

    if (previous && previous.id !== me.user.id) {
      this.clearState();
      this.reloadApp();
      return;
    }
    if (ev.userId !== undefined && previous && ev.userId !== previous.id) {
      this.clearState();
      this.reloadApp();
      return;
    }

    if (ev.type === 'logged_in') {
      if (this.router.url.startsWith('/login') || this.router.url.startsWith('/two-factor')) {
        const target = safeReturnUrl(this.router.parseUrl(this.router.url).queryParams['returnUrl']) ?? '/';
        await this.router.navigateByUrl(target);
      }
    } else if (ev.type === 'user_changed') {
      this.menus.set([]);
      this.menusLoaded.set(false);
    }
  }

  private isPublicUrl(url: string): boolean {
    return ['/login', '/forgot-password', '/reset-password', '/two-factor'].some((p) => url.startsWith(p));
  }
}
