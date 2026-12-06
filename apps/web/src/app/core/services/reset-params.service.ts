import { Injectable } from '@angular/core';

/**
 * Lee `token` y `email` de /reset-password, los guarda en memoria y los quita de la barra
 * (history.replaceState) antes de cualquier petición o recurso externo. El primer paso lo hace un
 * script inline en index.html (antes de cargar Angular); esto recoge `window.__resetParams`.
 */
@Injectable({ providedIn: 'root' })
export class ResetParamsService {
  token: string | null = null;
  email: string | null = null;

  capture(): void {
    // El script inline de index.html ya los guardó en una variable efímera y limpió la barra.
    const w = window as unknown as { __resetParams?: { token?: string | null; email?: string | null } };
    if (w.__resetParams) {
      this.token = w.__resetParams.token ?? null;
      this.email = w.__resetParams.email ?? null;
      delete w.__resetParams;
      return;
    }
    // Respaldo (por si el script no corrió): misma lógica aquí.
    if (typeof location === 'undefined' || !/^\/(reset-password|accept-invitation)/.test(location.pathname)) return;
    const params = new URLSearchParams(location.search);
    const token = params.get('token');
    const email = params.get('email');
    if (token) this.token = token;
    if (email) this.email = email;
    if (location.search) history.replaceState(history.state, '', location.pathname);
  }

  clear(): void {
    this.token = null;
    this.email = null;
  }
}
