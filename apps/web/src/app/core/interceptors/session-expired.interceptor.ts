import { HttpErrorResponse, HttpInterceptorFn } from '@angular/common/http';
import { inject } from '@angular/core';
import { Router } from '@angular/router';
import { tap } from 'rxjs';
import { AuthService, SKIP_SESSION_EXPIRED } from '../services/auth.service';

/**
 * 401/419 con sesión previa cargada → limpia estado, avisa a otras pestañas y va a /login con returnUrl.
 * Sin sesión previa (login, guards, desafío 2FA) no hace nada: la pantalla maneja su error.
 */
export const sessionExpiredInterceptor: HttpInterceptorFn = (req, next) => {
  const auth = inject(AuthService);
  const router = inject(Router);
  return next(req).pipe(
    tap({
      error: (err: unknown) => {
        if (!(err instanceof HttpErrorResponse)) return;
        if (err.status !== 401 && err.status !== 419) return;
        if (req.context.get(SKIP_SESSION_EXPIRED)) return;
        if (req.url.includes('/api/auth/login') || req.url.includes('/api/auth/two-factor-challenge')) return;
        if (!auth.isAuthenticated()) return;
        auth.sessionExpired(router.url);
      },
    }),
  );
};
