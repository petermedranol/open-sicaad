import { provideHttpClient, withInterceptors, withXsrfConfiguration } from '@angular/common/http';
import { ApplicationConfig, inject, provideAppInitializer, provideBrowserGlobalErrorListeners } from '@angular/core';
import { provideRouter } from '@angular/router';
import { provideIcons } from '@ng-icons/core';
import { environment } from '../environments/environment';
import { routes } from './app.routes';
import { credentialsInterceptor } from './core/interceptors/credentials.interceptor';
import { sessionExpiredInterceptor } from './core/interceptors/session-expired.interceptor';
import { ResetParamsService } from './core/services/reset-params.service';
import { ThemeService } from './core/services/theme.service';
import { APP_ICONS } from './shared/ui/icons';

export const appConfig: ApplicationConfig = {
  providers: [
    // Primero: quita token/email de /reset-password de la barra antes de cualquier petición.
    provideAppInitializer(() => inject(ResetParamsService).capture()),
    provideAppInitializer(() => void inject(ThemeService)),
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes),
    provideIcons(APP_ICONS),
    provideHttpClient(
      withXsrfConfiguration({ cookieName: 'XSRF-TOKEN', headerName: 'X-XSRF-TOKEN' }),
      // El mock (solo `--configuration mock`) va al final, por detrás del resto de interceptores.
      withInterceptors([credentialsInterceptor, sessionExpiredInterceptor, ...environment.extraInterceptors]),
    ),
  ],
};
