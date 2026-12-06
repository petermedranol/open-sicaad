import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { AuthService } from '../services/auth.service';

/** La pantalla del código 2FA solo existe tras un login que respondió two_factor_required. */
export const challengeGuard: CanActivateFn = () => {
  const auth = inject(AuthService);
  return auth.challengePending() ? true : inject(Router).createUrlTree(['/login']);
};
