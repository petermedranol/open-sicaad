import { expect, test } from '@playwright/test';

test.describe('enlace de reset', () => {
  test('la URL final no contiene token ni email y el formulario los usa', async ({ page }) => {
    await page.goto('/reset-password?token=valid-token&email=ana@example.org');
    await expect(page.getByText('ana@example.org')).toBeVisible();
    expect(page.url()).not.toMatch(/token|email/);
    expect(await page.evaluate(() => (window as unknown as { __resetParams?: unknown }).__resetParams)).toBeUndefined();
  });

  test('con sesión abierta el enlace sigue funcionando (sin redirigir al dashboard)', async ({ page }) => {
    await page.goto('/login');
    await page.getByLabel('Correo electrónico').fill('ana@example.org');
    await page.getByLabel('Contraseña', { exact: true }).fill('Password12345');
    await page.getByRole('button', { name: 'Iniciar sesión' }).click();
    await expect(page.getByTestId('welcome')).toBeVisible();
    await page.goto('/reset-password?token=valid-token&email=ana@example.org');
    await expect(page.getByRole('heading', { name: 'Nueva contraseña' })).toBeVisible();
    expect(page.url()).not.toContain('token');
  });
});
