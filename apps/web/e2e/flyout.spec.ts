import { expect, test } from '@playwright/test';

import { PASSWORD as pass, real, userFor } from './users';

// Cada tema usa su propio usuario (el colapso del sidebar se persiste en el servidor).
const tag = real ? 'real' : 'mock';

for (const [i, theme] of ['claro', 'oscuro'].entries()) {
  const user = userFor(`flyout${i + 1}`);
  test(`sidebar colapsado con flyout abierto (${theme}, ${tag})`, async ({ page }) => {
    if (theme === 'oscuro') await page.addInitScript(() => localStorage.setItem('open-sicaad:prefs:guest', JSON.stringify({ values: { theme: 'open-sicaad-dark' }, updated_at: null })));
    await page.goto('/login');
    await page.getByLabel('Correo electrónico').fill(user);
    await page.getByLabel('Contraseña', { exact: true }).fill(pass);
    await page.getByRole('button', { name: 'Iniciar sesión' }).click();
    await expect(page.getByTestId('welcome')).toBeVisible();
    if (theme === 'oscuro') await expect(page.locator('html')).toHaveAttribute('data-theme', 'open-sicaad-dark');

    // idempotente: si ya estaba colapsado (preferencia persistida) no lo alterna
    const rail = page.locator('a[data-menu="dashboard"][aria-label]');
    if (!(await rail.count())) await page.getByRole('button', { name: 'Mostrar u ocultar menú lateral' }).click();
    await expect(rail).toBeVisible();

    const group = page.locator('button[data-menu="settings"]');
    if (await group.count()) {
      await group.hover();
      const menu = page.getByRole('menu', { name: 'Configuración' });
      await expect(menu).toBeVisible();
      await expect(menu.getByRole('menuitem', { name: 'Seguridad' })).toBeVisible();
      await page.screenshot({ path: `e2e/screenshots/sidebar-flyout-${tag}-${theme}.png` });
      await menu.getByRole('menuitem', { name: 'Seguridad' }).focus();
      await page.keyboard.press('Escape');
      await expect(menu).toBeHidden();
      await expect(group).toBeFocused();
      await page.mouse.move(700, 500);
      await group.hover();
      await menu.getByRole('menuitem', { name: 'Seguridad' }).click();
      await expect(page).toHaveURL(/\/settings\/security/);
      await expect(menu).toBeHidden();
    } else {
      await rail.hover();
      await expect(page.getByRole('tooltip')).toHaveText('Inicio');
      await page.screenshot({ path: `e2e/screenshots/sidebar-flyout-${tag}-${theme}.png` });
    }
  });
}
