import { expect, test, type Page } from '@playwright/test';
import { PASSWORD } from './users';

// Página de muestra: solo existe en el build mock (`/dev/components`).
test.skip(process.env['E2E_MODE'] === 'real', 'La página /dev/components solo existe en el build mock');

async function open(page: Page) {
  await page.goto('/login');
  await page.getByLabel('Correo electrónico').fill('ana@example.org');
  await page.getByLabel('Contraseña', { exact: true }).fill(PASSWORD);
  await page.getByRole('button', { name: 'Iniciar sesión' }).click();
  await expect(page.getByTestId('welcome')).toBeVisible();
  await page.goto('/dev/components');
  await expect(page.getByTestId('dt-range')).toContainText('de 57');
}
const range = (p: Page) => p.getByTestId('dt-range');

test.describe('componentes compartidos', () => {
  test('paginar, cambiar tamaño, ordenar y refrescar', async ({ page }) => {
    await open(page);
    await expect(page.getByTestId('dt-row')).toHaveCount(5);
    await expect(range(page)).toHaveText('Mostrando 1–5 de 57');
    await page.getByRole('button', { name: 'Página siguiente' }).click();
    await expect(range(page)).toHaveText('Mostrando 6–10 de 57');
    await page.getByLabel('Filas por página').selectOption('25');
    await expect(page.getByTestId('dt-row')).toHaveCount(25);
    await expect(range(page)).toHaveText('Mostrando 1–25 de 57');
    await page.locator('[data-sort="name"]').click(); // ya ordenado asc por defecto → desc
    await expect(page.locator('th[aria-sort="descending"]')).toBeVisible();
    await page.getByTestId('dt-refresh').click();
    await expect(page.getByTestId('dt-row')).toHaveCount(25);
  });

  test('buscar con debounce y resaltado; estado vacío; limpiar', async ({ page }) => {
    await open(page);
    await page.getByRole('searchbox').or(page.locator('input[type=search]')).fill('sofia');
    await expect(page.locator('[data-testid=dt-row] mark').first()).toHaveText(/Sofía/i);
    await expect(range(page)).toContainText('de 5');
    await page.locator('input[type=search]').fill('zzzz');
    await expect(page.getByTestId('dt-empty')).toContainText('Sin resultados para tu búsqueda');
    await page.getByRole('button', { name: 'Limpiar búsqueda y filtros' }).click();
    await expect(range(page)).toContainText('de 57');
  });

  test('conserva el estado al recargar (página, tamaño y búsqueda)', async ({ page }) => {
    await open(page);
    await page.locator('input[type=search]').fill('luis');
    await expect(page.getByTestId('dt-row').first()).toContainText('Luis');
    await page.getByLabel('Filas por página').selectOption('10');
    await expect(page.getByLabel('Filas por página')).toHaveValue('10');
    await page.reload();
    await expect(page.locator('input[type=search]')).toHaveValue('luis');
    await expect(page.getByLabel('Filas por página')).toHaveValue('10');
    await expect(page.getByTestId('dt-row').first()).toContainText('Luis');
  });

  test('menú ⋮ con teclado, historial en el panel lateral', async ({ page }) => {
    await open(page);
    const trigger = page.getByRole('button', { name: /^Acciones para / }).first();
    await trigger.focus();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menu')).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Editar' })).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menuitem', { name: 'Historial' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(trigger).toBeFocused();
    await trigger.press('ArrowDown');
    await page.getByRole('menuitem', { name: 'Historial' }).click();
    await expect(page.getByTestId('audit-entry')).toHaveCount(10);
    await page.getByTestId('audit-more').click();
    await expect(page.getByTestId('audit-entry')).toHaveCount(20);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog', { name: 'Historial' })).toHaveCount(0);
  });

  test('selects: búsqueda, múltiple y asíncrono', async ({ page }) => {
    await open(page);
    await page.locator('#demo-campus').click();
    await page.getByRole('searchbox', { name: 'Buscar opciones' }).fill('sur');
    await page.getByRole('option', { name: 'Plantel Sur' }).click();
    await expect(page.getByTestId('campus-value')).toHaveText('Plantel Sur');
    await page.locator('#demo-multi').click();
    await page.getByRole('option', { name: 'Plantel Norte' }).click();
    await page.getByRole('option', { name: 'Plantel Este' }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('multi-value')).toHaveText('Plantel Norte, Plantel Este');
    await page.locator('#demo-async').click();
    await page.getByRole('searchbox', { name: 'Buscar opciones' }).fill('elena');
    const first = page.locator('[role=listbox] [role=option]').first();
    await expect(first).toContainText('Elena');
    await first.click();
    await expect(page.locator('#demo-async')).toContainText('Elena');
  });

  test('modal de formulario: 422 por campo con foco y confirmación al cerrar con cambios', async ({ page }) => {
    await open(page);
    await page.getByTestId('open-form').click();
    await page.locator('#name').fill('Pedro');
    await page.getByTestId('fm-submit').click();
    await expect(page.getByText('El correo ya está registrado.')).toBeVisible();
    await expect(page.locator('#name')).toBeFocused(); // primer campo con error
    await page.keyboard.press('Escape');
    await expect(page.getByText('¿Descartar los cambios?')).toBeVisible();
    await page.getByRole('button', { name: 'Descartar' }).click();
    await expect(page.getByRole('dialog', { name: 'Nuevo usuario' })).toHaveCount(0);
  });

  for (const theme of ['claro', 'oscuro']) {
    test(`capturas en tema ${theme}`, async ({ page }) => {
      if (theme === 'oscuro') await page.addInitScript(() => localStorage.setItem('open-sicaad:prefs:guest', JSON.stringify({ values: { theme: 'open-sicaad-dark' }, updated_at: null })));
      await open(page);
      await page.locator('input[type=search]').fill('a');
      await expect(page.locator('[data-testid=dt-row] mark').first()).toBeVisible();
      await page.screenshot({ path: `e2e/screenshots/components-${theme}.png`, fullPage: true });
      await page.getByRole('button', { name: /^Acciones para / }).first().click();
      await page.screenshot({ path: `e2e/screenshots/components-menu-${theme}.png` });
      await page.keyboard.press('Escape');
      await page.locator('#demo-campus').click();
      await page.screenshot({ path: `e2e/screenshots/components-select-${theme}.png` });
    });
  }
});
