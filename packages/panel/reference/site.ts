import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'

import { dist, suiteDir } from './start.ts'

const components = path.join(suiteDir, 'app-tanstack/components')
const hasSite = existsSync(path.join(components, 'LivePreviewPage'))
const script = path.join(dist, '../site/site.js')

if (hasSite) {
  const built = spawnSync(
    'bun',
    [
      'build',
      path.join(import.meta.dirname, 'site.tsx'),
      '--outdir',
      path.dirname(script),
      '--target',
      'browser',
      '--tsconfig-override',
      path.join(import.meta.dirname, 'site.tsconfig.json'),
    ],
    { stdio: 'inherit' },
  )
  if (built.status !== 0) {
    process.exit(1)
  }
}

const html = `<!doctype html>
<html lang="en">
  <body>
    <div id="site"></div>
    <script type="module" src="/live-preview/_site.js"></script>
  </body>
</html>`

export const answerSite = (pathname: string) => {
  if (!hasSite || !/^\/live-preview(\/|$)/.test(pathname)) {
    return undefined
  }
  const [body, type] = pathname.endsWith('/_site.js')
    ? [readFileSync(script, 'utf8'), 'text/javascript']
    : [html, 'text/html']
  return new Response(body, { headers: { 'content-type': `${type}; charset=utf-8` } })
}
