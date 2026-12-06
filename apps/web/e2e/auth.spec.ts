import { expect, test, type Page } from '@playwright/test';

import { PASSWORD, real, totp, userFor } from './users';

const RESET_USER = userFor('reset');
const SHOTS = 'e2e/screenshots';

async function login(page: Page, email = 'ana@example.org', password = PASSWORD) {
  await page.goto('/login');
  await page.getByLabel('Correo electrónico').fill(email);
  await page.getByLabel('Contraseña', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Iniciar sesión' }).click();
}

test.describe('autenticación', () => {
  test('login correcto llega al dashboard', async ({ page }) => {
    await login(page);
    await expect(page).toHaveURL('/');
    await expect(page.getByTestId('welcome')).toContainText('Ana Gómez Rivera');
    await expect(page.getByRole('link', { name: 'Seguridad' }).first()).toBeVisible(); // sidebar desde /api/me/menus
  });

  test('credenciales malas muestran el error genérico', async ({ page }) => {
    await login(page, 'ana@example.org', 'incorrecta');
    await expect(page.getByTestId('login-error')).toHaveText(/Credenciales inválidas/);
    await expect(page).toHaveURL(/\/login/);
  });

  test('logout regresa a login', async ({ page }) => {
    await login(page);
    await expect(page).toHaveURL('/');
    await page.getByRole('button', { name: 'Menú de usuario' }).click();
    await page.getByTestId('logout').click();
    await expect(page).toHaveURL(/\/login/);
    await page.goto('/');
    await expect(page).toHaveURL(/\/login/); // ya no hay sesión
  });

  test('ruta protegida sin sesión conserva returnUrl y vuelve tras login', async ({ page }) => {
    await page.goto('/settings/security');
    await expect(page).toHaveURL(/\/login\?returnUrl=%2Fsettings%2Fsecurity/);
    await page.getByLabel('Correo electrónico').fill('ana@example.org');
    await page.getByLabel('Contraseña', { exact: true }).fill(PASSWORD);
    await page.getByRole('button', { name: 'Iniciar sesión' }).click();
    await expect(page).toHaveURL('/settings/security');
  });

  test('login con 2FA: código y código de respaldo', async ({ page }) => {
    await login(page, 'twofa@example.org');
    await expect(page).toHaveURL(/\/two-factor-challenge/);
    await page.getByLabel('Dígito 1').click();
    await page.keyboard.type('000000');
    await page.getByRole('button', { name: 'Verificar' }).click();
    await expect(page.getByTestId('challenge-error')).toHaveText('Código inválido');
    await page.getByRole('button', { name: 'Usar un código de respaldo' }).click();
    await page.getByLabel('Código de respaldo').fill('AAAA-BBBB-CCCC');
    await page.getByRole('button', { name: 'Verificar' }).click();
    await expect(page).toHaveURL('/');
  });

  test('/reset-password quita token y email de la barra antes de peticiones', async ({ page }) => {
    const requests: string[] = [];
    page.on('request', (r) => requests.push(r.url()));
    await page.goto(`/reset-password?token=valid-token&email=${RESET_USER}`);
    await expect(page.getByText(RESET_USER)).toBeVisible();
    expect(page.url()).not.toContain('token');
    expect(requests.some((u) => u.includes('token='))).toBe(true); // solo el documento inicial lo trae
    expect(requests.filter((u) => /\/api\/|\/sanctum\//.test(u)).every((u) => !u.includes('token'))).toBe(true);
    await page.getByLabel('Contraseña nueva').fill('NuevaClave12345');
    await page.getByLabel('Confirmar contraseña').fill('NuevaClave12345');
    await page.getByRole('button', { name: 'Restablecer contraseña' }).click();
    await expect(page).toHaveURL(/\/login/);
  });

  test('ruta inexistente muestra 404 real', async ({ page }) => {
    await page.goto('/no-existe');
    await expect(page.getByRole('heading', { name: 'Página no encontrada' })).toBeVisible();
    await expect(page).toHaveURL('/no-existe');
  });

  test('super_admin sin 2FA es llevado a Seguridad con aviso fijo', async ({ page }) => {
    await login(page, 'super@example.org');
    await expect(page).toHaveURL(/\/settings\/security/);
    await expect(page.getByTestId('enroll-notice')).toBeVisible();
    await page.goto('/');
    await expect(page).toHaveURL(/\/settings\/security/);
  });

  test('2FA: enrolar con confirmación de contraseña, códigos de respaldo una sola vez', async ({ page }) => {
    await login(page, userFor('enroll'));
    await expect(page).toHaveURL('/');
    await page.goto('/settings/security');
    await page.getByTestId('enable-2fa').click();
    await page.getByLabel('Contraseña', { exact: true }).last().fill(PASSWORD); // modal 423
    await page.getByRole('button', { name: 'Confirmar', exact: true }).click();
    await expect(page.getByTestId('tf-secret')).toBeVisible();
    const secret = (await page.getByTestId('tf-secret').innerText()).trim();
    await page.getByLabel('Dígito 1').click();
    await page.keyboard.type(real ? totp(secret) : '123456'); // real: TOTP calculado con el secreto de /enable
    await page.getByRole('button', { name: 'Confirmar y activar' }).click();
    await expect(page.getByTestId('recovery-codes')).toBeVisible();
    await expect(page.getByText('no se volverán a mostrar')).toBeVisible();
    await page.getByRole('button', { name: 'Ya los guardé' }).click();
    await expect(page.getByTestId('recovery-codes')).toHaveCount(0);
    await expect(page.getByText('Activada en tu cuenta')).toBeVisible();
  });
});

test.describe('sincronización entre pestañas (BroadcastChannel)', () => {
  test('logout en una pestaña lleva la otra a /login en ≤ 2 s', async ({ context }) => {
    const a = await context.newPage();
    await login(a);
    await expect(a).toHaveURL('/');
    const b = await context.newPage();
    await b.goto('/settings/security');
    await expect(b.getByRole('heading', { name: 'Seguridad' })).toBeVisible();

    await a.getByRole('button', { name: 'Menú de usuario' }).click();
    await a.getByTestId('logout').click();
    await expect(b).toHaveURL(/\/login/, { timeout: 2000 });
    await expect(b.getByText('Tu sesión se cerró en otra pestaña')).toBeVisible();
  });

  test('login en una pestaña mueve a la otra (en /login) al dashboard', async ({ context }) => {
    const a = await context.newPage();
    const b = await context.newPage();
    await b.goto('/login');
    await expect(b.getByRole('button', { name: 'Iniciar sesión' })).toBeVisible();
    await login(a);
    await expect(a).toHaveURL('/');
    await expect(b).toHaveURL('/', { timeout: 2000 });
  });

  test('el mensaje del canal no lleva datos personales', async ({ context }) => {
    const a = await context.newPage();
    const b = await context.newPage();
    await b.goto('/login');
    await b.evaluate(() => {
      (window as unknown as { __msgs: unknown[] }).__msgs = [];
      const ch = new BroadcastChannel('open-sicaad-auth');
      ch.onmessage = (e) => (window as unknown as { __msgs: unknown[] }).__msgs.push(e.data);
    });
    await login(a);
    await expect(a).toHaveURL('/');
    await expect.poll(() => b.evaluate(() => (window as unknown as { __msgs: unknown[] }).__msgs.length)).toBeGreaterThan(0);
    const msgs = await b.evaluate(() => (window as unknown as { __msgs: Record<string, unknown>[] }).__msgs);
    for (const m of msgs) expect(Object.keys(m).every((k) => ['type', 'userId', 'at'].includes(k))).toBe(true);
    expect(JSON.stringify(msgs)).not.toMatch(/ana@example|Ana|Password/);
  });
});

test.describe('capturas', () => {
  for (const theme of ['claro', 'oscuro']) {
    test(`login y dashboard en tema ${theme}`, async ({ page }) => {
      if (theme === 'oscuro') await page.addInitScript(() => localStorage.setItem('open-sicaad:prefs:guest', JSON.stringify({ values: { theme: 'open-sicaad-dark' }, updated_at: null })));
      await page.goto('/login');
      await expect(page.getByRole('button', { name: 'Iniciar sesión' })).toBeVisible();
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme === 'oscuro' ? 'open-sicaad-dark' : 'open-sicaad');
      await page.screenshot({ path: `${SHOTS}/login-${theme}.png` });
      await login(page);
      await expect(page.getByTestId('welcome')).toBeVisible();
      await page.screenshot({ path: `${SHOTS}/dashboard-${theme}.png` });
    });
  }
});
