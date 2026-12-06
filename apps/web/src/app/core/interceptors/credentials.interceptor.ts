import { HttpInterceptorFn } from '@angular/common/http';

/** Sesión por cookie (Sanctum SPA): siempre con credenciales y marca de petición AJAX. */
export const credentialsInterceptor: HttpInterceptorFn = (req, next) =>
  next(req.clone({ withCredentials: true, setHeaders: { 'X-Requested-With': 'XMLHttpRequest', Accept: 'application/json' } }));
