import { defineConfig } from '@playwright/test'
import path from 'node:path'

import base from '../playwright.config.ts'

export default defineConfig({
  ...base,
  outputDir: path.join(process.env.PANEL_WORK!, 'test-results'),
  reporter: [
    ['line'],
    ['json', { outputFile: path.join(process.env.PANEL_WORK!, 'results.json') }],
  ],
  retries: 2,
  testDir: path.resolve(import.meta.dirname, '..'),
  use: { ...base.use, trace: 'off' },
  workers: Number(process.env.PANEL_WORKERS ?? 1),
})
