import { HttpClient } from '@angular/common/http';
import { DestroyRef, Injectable, inject, signal } from '@angular/core';
import { firstValueFrom, timeout } from 'rxjs';
import { ApiConfigService } from './api-config.service';

export const PREFS_PREFIX = 'open-sicaad:prefs:';
/** Puntero al usuario actual: lo lee el script de index.html para pintar el tema sin parpadeo. */
export const PREFS_CURRENT_KEY = 'open-sicaad:prefs:current';
const GUEST = 'guest';
const SYNC_DEBOUNCE_MS = 10_000;
const LOGOUT_PUT_TIMEOUT_MS = 2_000;

interface Stored {
  values: Record<string, unknown>;
  updated_at: string | null;
}

/**
 * Convención del proyecto: todo estado de UI se persiste siempre (ver docs/frontend/ui-design-rules.md).
 * Capa 1: localStorage (inmediata, `open-sicaad:prefs:<userId>`; `guest` antes del login, solo tema).
 * Capa 2: servidor (GET/PUT /api/me/preferences); gana el más reciente por updated_at.
 */
@Injectable({ providedIn: 'root' })
export class PreferencesService {
  private readonly http = inject(HttpClient);
  private readonly api = inject(ApiConfigService);

  private readonly values = signal<Record<string, unknown>>(this.readLocal(GUEST).values);
  private userId: number | typeof GUEST = GUEST;
  private updatedAt: string | null = this.readLocal(GUEST).updated_at;
  private dirty = false;
  private syncTimer?: ReturnType<typeof setTimeout>;

  constructor() {
    const onStorage = (e: StorageEvent) => {
      if (e.key !== this.key(this.userId) || !e.newValue) return;
      const s = this.parse(e.newValue);
      if (s) {
        this.updatedAt = s.updated_at;
        this.values.set(s.values);
      }
    };
    if (typeof window !== 'undefined') {
      window.addEventListener('storage', onStorage);
      inject(DestroyRef).onDestroy(() => {
        window.removeEventListener('storage', onStorage);
        clearTimeout(this.syncTimer);
      });
    }
  }

  /** Lectura reactiva (se puede usar dentro de computed/template). */
  get<T>(key: string, fallback: T): T {
    const v = this.values()[key];
    return v === undefined ? fallback : (v as T);
  }

  set(key: string, value: unknown): void {
    this.values.update((v) => ({ ...v, [key]: value }));
    this.updatedAt = new Date().toISOString();
    this.writeLocal(this.userId, { values: this.values(), updated_at: this.updatedAt });
    if (key === 'theme') this.writeGuestTheme(value);
    if (this.userId !== GUEST) {
      this.dirty = true;
      clearTimeout(this.syncTimer);
      this.syncTimer = setTimeout(() => void this.push().catch(() => undefined), SYNC_DEBOUNCE_MS);
    }
  }

  /** Tras /api/me: carga local, pide el servidor, gana el más reciente. Nunca lanza. */
  async hydrate(userId: number): Promise<void> {
    this.userId = userId;
    const local = this.readLocal(userId);
    let winner = local;
    if (local.updated_at === null && Object.keys(local.values).length === 0) {
      // Primer uso local del usuario: hereda el tema del invitado.
      const guestTheme = this.readLocal(GUEST).values['theme'];
      if (guestTheme !== undefined) winner = { values: { theme: guestTheme }, updated_at: null };
    }
    try {
      const res = await firstValueFrom(
        this.http.get<{ preferences: Record<string, unknown> | null; updated_at: string | null }>(this.api.url('/api/me/preferences')).pipe(timeout(3000)),
      );
      const server: Stored = { values: res.preferences ?? {}, updated_at: res.updated_at };
      if (time(server.updated_at) > time(local.updated_at)) winner = server;
      else if (time(local.updated_at) > time(server.updated_at)) this.dirty = true;
    } catch {
      /* sin servidor: se queda lo local */
    }
    this.values.set(winner.values);
    this.updatedAt = winner.updated_at;
    this.writeLocal(userId, winner);
    try {
      localStorage.setItem(PREFS_CURRENT_KEY, String(userId));
    } catch {
      /* sin almacenamiento */
    }
    if (this.dirty) void this.push().catch(() => undefined);
  }

  /** PUT al servidor ahora (si hay cambios sin enviar). */
  async push(): Promise<void> {
    if (this.userId === GUEST) return;
    clearTimeout(this.syncTimer);
    this.dirty = false;
    try {
      const res = await firstValueFrom(this.http.put<{ updated_at: string }>(this.api.url('/api/me/preferences'), { preferences: this.values() }));
      if (res?.updated_at) {
        this.updatedAt = res.updated_at;
        this.writeLocal(this.userId, { values: this.values(), updated_at: this.updatedAt });
      }
    } catch (err) {
      this.dirty = true;
      throw err;
    }
  }

  /** Antes del POST de logout: PUT con timeout corto; si falla, se cierra sesión igual (queda en local). */
  async flushForLogout(): Promise<void> {
    if (this.userId === GUEST) return;
    try {
      await firstValueFrom(
        this.http.put<{ updated_at: string }>(this.api.url('/api/me/preferences'), { preferences: this.values() }).pipe(timeout(LOGOUT_PUT_TIMEOUT_MS)),
      );
    } catch {
      /* queda en local */
    }
  }

  /** Al cerrar sesión: vuelve al estado de invitado (solo tema). */
  reset(): void {
    clearTimeout(this.syncTimer);
    this.dirty = false;
    this.userId = GUEST;
    const g = this.readLocal(GUEST);
    this.updatedAt = g.updated_at;
    this.values.set(g.values);
    try {
      localStorage.setItem(PREFS_CURRENT_KEY, GUEST);
    } catch {
      /* sin almacenamiento */
    }
  }

  // --- almacenamiento local ---
  private key(id: number | string): string {
    return PREFS_PREFIX + id;
  }

  private parse(raw: string): Stored | null {
    try {
      const o = JSON.parse(raw) as Stored;
      return o && typeof o === 'object' && o.values && typeof o.values === 'object' ? { values: o.values, updated_at: o.updated_at ?? null } : null;
    } catch {
      return null;
    }
  }

  private readLocal(id: number | string): Stored {
    try {
      const raw = localStorage.getItem(this.key(id));
      if (raw) return this.parse(raw) ?? { values: {}, updated_at: null };
    } catch {
      /* sin almacenamiento */
    }
    return { values: {}, updated_at: null };
  }

  private writeLocal(id: number | string, s: Stored): void {
    try {
      localStorage.setItem(this.key(id), JSON.stringify(s));
    } catch {
      /* la app funciona igual */
    }
  }

  private writeGuestTheme(theme: unknown): void {
    if (this.userId === GUEST) return;
    const g = this.readLocal(GUEST);
    this.writeLocal(GUEST, { values: { ...g.values, theme }, updated_at: g.updated_at });
  }
}

const time = (iso: string | null): number => (iso ? Date.parse(iso) || 0 : 0);
