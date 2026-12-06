import { DestroyRef, Injectable, inject } from '@angular/core';
import { Subject } from 'rxjs';

export type AuthEventType = 'logged_in' | 'logged_out' | 'session_expired' | 'user_changed';

/** Payload del canal: nunca tokens, datos personales ni respuestas de la API. */
export interface AuthEvent {
  type: AuthEventType;
  userId?: number;
  at: number;
}

export const AUTH_CHANNEL = 'open-sicaad-auth';
export const AUTH_STORAGE_KEY = 'open-sicaad-auth-event';
const TYPES: readonly string[] = ['logged_in', 'logged_out', 'session_expired', 'user_changed'];

/** Normaliza un mensaje externo: solo { type, userId?, at }; cualquier otro campo se descarta. */
export function parseAuthEvent(raw: unknown): AuthEvent | null {
  if (typeof raw === 'string') {
    try {
      raw = JSON.parse(raw);
    } catch {
      return null;
    }
  }
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Record<string, unknown>;
  if (typeof r['type'] !== 'string' || !TYPES.includes(r['type']) || typeof r['at'] !== 'number') return null;
  const ev: AuthEvent = { type: r['type'] as AuthEventType, at: r['at'] };
  if (typeof r['userId'] === 'number') ev.userId = r['userId'];
  return ev;
}

/**
 * Sincroniza la sesión entre pestañas. El mensaje es solo un aviso: quien lo recibe
 * re-verifica con GET /api/me (ver AuthService.handleRemoteEvent).
 */
@Injectable({ providedIn: 'root' })
export class AuthSyncService {
  private readonly channel: BroadcastChannel | null =
    typeof BroadcastChannel !== 'undefined' ? new BroadcastChannel(AUTH_CHANNEL) : null;
  private readonly subject = new Subject<AuthEvent>();
  readonly events$ = this.subject.asObservable();

  constructor() {
    const destroyRef = inject(DestroyRef);
    if (this.channel) {
      // BroadcastChannel no entrega a la misma instancia que envía: los mensajes propios se ignoran.
      this.channel.onmessage = (e: MessageEvent) => this.receive(e.data);
      destroyRef.onDestroy(() => this.channel?.close());
    } else if (typeof window !== 'undefined') {
      // Respaldo solo si BroadcastChannel no existe.
      const onStorage = (e: StorageEvent) => {
        if (e.key === AUTH_STORAGE_KEY && e.newValue) this.receive(e.newValue);
      };
      window.addEventListener('storage', onStorage);
      destroyRef.onDestroy(() => window.removeEventListener('storage', onStorage));
    }
  }

  emit(type: AuthEventType, userId?: number): void {
    const payload: AuthEvent = { type, at: Date.now() };
    if (userId !== undefined) payload.userId = userId;
    if (this.channel) {
      this.channel.postMessage(payload);
      return;
    }
    try {
      localStorage.setItem(AUTH_STORAGE_KEY, JSON.stringify(payload));
      localStorage.removeItem(AUTH_STORAGE_KEY);
    } catch {
      /* almacenamiento no disponible */
    }
  }

  private receive(raw: unknown): void {
    const ev = parseAuthEvent(raw);
    if (ev) this.subject.next(ev);
  }
}
