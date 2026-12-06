import { Routes } from '@angular/router';
import { mockApiInterceptor } from './mock-api';

/** Página de muestra de componentes compartidos: solo existe en el build mock. */
const extraRoutes: Routes = [
  { path: 'dev/components', title: 'Componentes · Open SICAAD', loadComponent: () => import('../app/features/dev/components.page').then((m) => m.DevComponentsPage) },
];

/** Solo para `--configuration mock` (desarrollo y Playwright): simula el contrato HTTP en el navegador. */
export const environment = {
  mock: true,
  apiBase: '',
  extraInterceptors: [mockApiInterceptor],
  extraRoutes,
};
