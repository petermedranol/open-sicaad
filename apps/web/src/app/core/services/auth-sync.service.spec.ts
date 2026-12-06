import { TestBed } from '@angular/core/testing';
import { AUTH_CHANNEL, AuthEvent, AuthSyncService, parseAuthEvent } from './auth-sync.service';

const wait = (ms = 30) => new Promise((r) => setTimeout(r, ms));

describe('AuthSyncService', () => {
  it('entrega el evento a otra instancia y no a la propia', async () => {
    const a = TestBed.inject(AuthSyncService);
    const b = TestBed.runInInjectionContext(() => new AuthSyncService());
    const gotA: AuthEvent[] = [];
    const gotB: AuthEvent[] = [];
    a.events$.subscribe((e) => gotA.push(e));
    b.events$.subscribe((e) => gotB.push(e));
    a.emit('logged_out', 7);
    await wait();
    expect(gotA).toEqual([]);
    expect(gotB.length).toBe(1);
    expect(gotB[0].type).toBe('logged_out');
    expect(gotB[0].userId).toBe(7);
  });

  it('el payload emitido solo trae type, userId y at', async () => {
    const svc = TestBed.inject(AuthSyncService);
    const spy = new BroadcastChannel(AUTH_CHANNEL);
    const received: unknown[] = [];
    spy.onmessage = (e) => received.push(e.data);
    svc.emit('user_changed', 3);
    svc.emit('session_expired');
    await wait();
    spy.close();
    expect(received.length).toBe(2);
    expect(Object.keys(received[0] as object).sort()).toEqual(['at', 'type', 'userId']);
    expect(Object.keys(received[1] as object).sort()).toEqual(['at', 'type']);
  });

  it('descarta campos extra y mensajes inválidos al recibir', () => {
    expect(parseAuthEvent({ type: 'logged_in', at: 1, userId: 2, token: 'x', email: 'a@b' })).toEqual({ type: 'logged_in', at: 1, userId: 2 });
    expect(parseAuthEvent({ type: 'otro', at: 1 })).toBeNull();
    expect(parseAuthEvent('no-json')).toBeNull();
    expect(parseAuthEvent(null)).toBeNull();
  });
});
