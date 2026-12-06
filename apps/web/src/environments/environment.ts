import { HttpInterceptorFn } from '@angular/common/http';
import { Routes } from '@angular/router';

/** Build por defecto: le pega a la API real (mismo origen vía Caddy). Sin mock. */
export const environment: { mock: boolean; apiBase: string; extraInterceptors: HttpInterceptorFn[]; extraRoutes: Routes } = {
  mock: false,
  apiBase: '',
  extraInterceptors: [],
  extraRoutes: [],
};
