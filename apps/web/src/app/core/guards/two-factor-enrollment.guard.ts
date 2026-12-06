import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { AuthService } from '../services/auth.service';

/** Si el servidor exige 2FA y el usuario no lo tiene (o no lo pasó en esta sesión), solo puede ir a Seguridad. */
export const twoFactorEnrollmentGuard: CanActivateFn = async (_route, state) => {
  const auth = inject(AuthService);
  const router = inject(Router);
  const me = await auth.ensureLoaded();
  const tf = me?.two_factor;
  if (!tf || !tf.required || (tf.enabled && tf.satisfied)) return true;
  if (state.url.startsWith('/settings/security')) return true;
  return router.createUrlTree(['/settings/security'], { queryParams: { enroll: '1' } });
};
