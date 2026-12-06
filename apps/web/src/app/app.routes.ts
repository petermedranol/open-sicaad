import { Routes } from '@angular/router';
import { environment } from '../environments/environment';
import { authGuard } from './core/guards/auth.guard';
import { challengeGuard } from './core/guards/challenge.guard';
import { guestGuard } from './core/guards/guest.guard';
import { twoFactorEnrollmentGuard } from './core/guards/two-factor-enrollment.guard';

export const routes: Routes = [
  // Grupo con sesión primero: un padre '' sin hijo para '' también casaría con '/' (Angular lo da por bueno).
  {
    path: '',
    loadComponent: () => import('./shared/layouts/app-layout').then((m) => m.AppLayoutComponent),
    canActivate: [authGuard],
    canActivateChild: [twoFactorEnrollmentGuard],
    children: [
      { path: '', pathMatch: 'full', title: 'Inicio · Open SICAAD', loadComponent: () => import('./features/dashboard/dashboard.page').then((m) => m.DashboardPage) },
      { path: 'dashboard', title: 'Inicio · Open SICAAD', loadComponent: () => import('./features/dashboard/dashboard.page').then((m) => m.DashboardPage) },
      { path: 'settings/users', title: 'Usuarios · Open SICAAD', loadComponent: () => import('./features/settings/users/users.page').then((m) => m.UsersPage) },
      // Menús declarados por el backend cuyas pantallas aún no existen: "Próximamente".
      ...['settings', 'settings/accesses', 'settings/security-admin', 'platform', 'platform/institutions'].map((path) => ({
        path, title: 'Próximamente · Open SICAAD', loadComponent: () => import('./features/coming-soon/coming-soon.page').then((m) => m.ComingSoonPage),
      })),
      { path: 'settings/security', title: 'Seguridad · Open SICAAD', loadComponent: () => import('./features/settings/security/security.page').then((m) => m.SecurityPage) },
    ],
  },
  {
    path: '',
    loadComponent: () => import('./shared/layouts/auth-layout').then((m) => m.AuthLayoutComponent),
    canActivate: [guestGuard],
    children: [
      { path: 'login', title: 'Iniciar sesión · Open SICAAD', loadComponent: () => import('./features/auth/pages/login.page').then((m) => m.LoginPage) },
      { path: 'forgot-password', title: 'Recuperar contraseña · Open SICAAD', loadComponent: () => import('./features/auth/pages/forgot-password.page').then((m) => m.ForgotPasswordPage) },
      { path: 'two-factor-challenge', title: 'Verificación · Open SICAAD', canActivate: [challengeGuard], loadComponent: () => import('./features/auth/pages/two-factor-challenge.page').then((m) => m.TwoFactorChallengePage) },
    ],
  },
  // La invitación (como el reset) debe funcionar aunque haya sesión: sin guestGuard.
  {
    path: 'accept-invitation',
    loadComponent: () => import('./shared/layouts/auth-layout').then((m) => m.AuthLayoutComponent),
    children: [
      { path: '', title: 'Crea tu contraseña · Open SICAAD', data: { mode: 'invitation' }, loadComponent: () => import('./features/auth/pages/reset-password.page').then((m) => m.ResetPasswordPage) },
    ],
  },
  // El enlace de reset debe funcionar aunque ya haya sesión: sin guestGuard.
  {
    path: 'reset-password',
    loadComponent: () => import('./shared/layouts/auth-layout').then((m) => m.AuthLayoutComponent),
    children: [
      { path: '', title: 'Nueva contraseña · Open SICAAD', loadComponent: () => import('./features/auth/pages/reset-password.page').then((m) => m.ResetPasswordPage) },
    ],
  },
  ...environment.extraRoutes,
  { path: '**', title: 'No encontrada · Open SICAAD', loadComponent: () => import('./features/not-found/not-found.page').then((m) => m.NotFoundPage) },
];
