import { type BrowserType, chromium, defineConfig } from '@playwright/test'
import { registerHooks } from 'node:module'
import path from 'node:path'

import base from '../playwright.config.ts'

registerHooks({
  resolve: (specifier, context, nextResolve) =>
    specifier === 'seroval'
      ? {
          shortCircuit: true,
          url: 'data:text/javascript,export const fromJSON = (data) => ({ data })',
        }
      : nextResolve(specifier, context),
})

const launch = chromium.launch.bind(chromium)

chromium.launch = async (...args: Parameters<BrowserType['launch']>) => {
  const browser = await launch(...args)
  browser.on('context', (context) =>
    context.on('page', (page) => page.on('filechooser', () => undefined)),
  )
  return browser
}

export default defineConfig({
  ...base,
  outputDir: path.join(process.env.PANEL_WORK!, 'test-results'),
  reporter: [
    ['line'],
    ['json', { outputFile: path.join(process.env.PANEL_WORK!, 'results.json') }],
  ],
  retries: Number(process.env.PANEL_RETRIES),
  testDir: path.resolve(import.meta.dirname, '..'),
  use: { ...base.use, trace: 'off' },
  workers: Number(process.env.PANEL_WORKERS ?? 1),
})
