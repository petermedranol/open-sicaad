import { expect, test, type Page } from '@playwright/test';
import { PASSWORD as pass, userFor } from './users';

const toggle = (p: Page) => p.getByRole('button', { name: 'Mostrar u ocultar menú lateral' });

async function login(page: Page, user: string) {
  await page.goto('/login');
  await page.getByLabel('Correo electrónico').fill(user);
  await page.getByLabel('Contraseña', { exact: true }).fill(pass);
  await page.getByRole('button', { name: 'Iniciar sesión' }).click();
  await expect(page.getByTestId('welcome')).toBeVisible();
}
const collapsed = (p: Page) => p.locator('aside').evaluate((e) => e.classList.contains('w-16'));

test.describe('preferencias de UI', () => {
  test('colapsar → refresh → sigue colapsado (sin parpadeo)', async ({ page }) => {
    await login(page, userFor('prefs1'));
    if (await collapsed(page)) await toggle(page).click(); // parte de expandido
    await toggle(page).click();
    expect(await collapsed(page)).toBe(true);
    await page.reload();
    await expect(page.locator('aside')).toHaveClass(/w-16/);
  });

  test('colapsar → logout → borrar localStorage → login → sigue colapsado (viene del servidor)', async ({ page }) => {
    const user = userFor('prefs2');
    await login(page, user);
    if (await collapsed(page)) await toggle(page).click();
    await toggle(page).click();
    await expect(page.locator('aside')).toHaveClass(/w-16/);
    await page.getByRole('button', { name: 'Menú de usuario' }).click();
    await page.getByTestId('logout').click();
    await expect(page).toHaveURL(/\/login/);
    await page.evaluate(() => localStorage.clear());
    await login(page, user);
    await expect(page.locator('aside')).toHaveClass(/w-16/);
  });
});
