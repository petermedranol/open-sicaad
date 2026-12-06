import { defineConfig, devices } from '@playwright/test';

// E2E_MODE=mock (default): sirve el build `--configuration mock` (dist/mock/browser) con fallback SPA.
// E2E_MODE=real: usa E2E_BASE_URL (stack completo detrás de Caddy, API real, sin mock).
const mock = (process.env['E2E_MODE'] ?? 'mock') === 'mock';
const baseURL = mock ? 'http://127.0.0.1:4300' : (process.env['E2E_BASE_URL'] || 'http://host.docker.internal:8100');

export default defineConfig({
  testDir: './e2e',
  timeout: 30_000,
  expect: { timeout: 5_000 },
  fullyParallel: true,
  reporter: [['list']],
  outputDir: 'test-results',
  use: { baseURL, locale: 'es-MX', trace: 'off', ...devices['Desktop Chrome'], viewport: { width: 1280, height: 800 } },
  webServer: mock
    ? { command: 'node e2e/serve.mjs dist/mock/browser 4300', url: 'http://127.0.0.1:4300', reuseExistingServer: false }
    : undefined,
});
