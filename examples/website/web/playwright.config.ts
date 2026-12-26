import { defineConfig, devices } from '@playwright/test'

export default defineConfig({
  testDir: './tests/e2e',
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  workers: 1,
  use: { trace: 'on-first-retry' },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'], channel: 'chromium' },
    },
  ],
  webServer: [
    {
      command: 'cargo run -- start --port 3001',
      cwd: '..',
      reuseExistingServer: true,
      timeout: 10 * 60 * 1000,
      url: 'http://localhost:3001/api/users/init',
    },
    {
      command: 'bun run build && bun run start',
      reuseExistingServer: true,
      timeout: 5 * 60 * 1000,
      url: 'http://localhost:3000',
    },
  ],
})
