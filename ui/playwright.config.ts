import { defineConfig } from '@playwright/test';
export default defineConfig({
  webServer: process.env.IDEN_TEST_BINARY ? {
    command: 'node scripts/test-server.mjs',
    url: process.env.IDEN_TEST_URL || 'http://127.0.0.1:8082',
    reuseExistingServer: false,
    timeout: 30000,
    gracefulShutdown: { signal: 'SIGTERM', timeout: 5000 },
  } : undefined,
  testDir: './tests',
  workers: 1,
  projects: [{ name: 'chromium' }, ...(process.env.WEBKIT_PATH ? [{ name: 'ios-webkit', use: { browserName: 'webkit' as const, viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, launchOptions: { executablePath: process.env.WEBKIT_PATH } } }] : [])],
  use: {
    baseURL: process.env.IDEN_TEST_URL || 'http://127.0.0.1:8082',
    launchOptions: process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {},
  },
});
