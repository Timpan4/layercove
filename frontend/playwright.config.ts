import { defineConfig, devices } from '@playwright/test';

// Runs against an already-running LayerCove server (CI: the production image
// from docker-compose.test.yml on port 8001). Each run leaves an HTML report
// and, on failure, a trace of the retry in playwright-report/ for replay.
export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  // Recording every test's trace costs about 20% more CPU. Record the retry of
  // a failed test instead, and still fail the run if that retry passes.
  retries: 1,
  failOnFlakyTests: true,
  // Leave room for the server and other work on a shared workstation.
  workers: process.env.CI ? undefined : 4,
  reporter: [['list'], ['html', { open: 'never' }]],
  use: {
    baseURL: process.env.LAYERCOVE_URL || 'http://localhost:8001',
    trace: 'on-first-retry',
    screenshot: 'only-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
});
