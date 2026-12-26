import type { Plugin } from 'vitest/config'

import path from 'node:path'

const testDir = path.join(process.cwd(), 'test')
const overlayDir = path.join(testDir, '__cargohold')

const overlay = (file: string) => JSON.stringify(path.join(overlayDir, file))

const replaceOnce = (code: string, from: string, to: string, file: string) => {
  const parts = code.split(from)
  if (parts.length !== 2) {
    throw new Error(`Expected exactly one "${from}" in ${file}, found ${parts.length - 1}`)
  }
  return parts.join(to)
}

const standIns: Record<string, string> = {
  '__helpers/shared/clearAndSeed/resetAndSeed.ts': 'resetAndSeed.ts',
  '__helpers/shared/createTestRequestHandler.ts': 'createTestRequestHandler.ts',
}

export const cargoholdPlugin = (replace: boolean): Plugin => ({
  name: 'cargohold',
  enforce: 'pre',
  load(id) {
    const standIn = replace && standIns[path.relative(testDir, id)]
    if (standIn) {
      return `export * from ${JSON.stringify(path.join(overlayDir, standIn))}`
    }
  },
  transform(code, id) {
    const file = path.relative(testDir, id)

    if (file === 'dbAdapters.ts') {
      return replaceOnce(
        code,
        'fs.writeFileSync(',
        '((file: string, text: string) => { if (!fs.existsSync(file) || fs.readFileSync(file, "utf8") !== text) { fs.writeFileSync(`${file}.${process.pid}`, text); fs.renameSync(`${file}.${process.pid}`, file) } })(',
        file,
      )
    }

    if (!replace || file.startsWith('..') || file.startsWith('__cargohold')) {
      return
    }

    let changed = code
    if (file === '__helpers/int/vitest.ts') {
      changed = replaceOnce(
        changed,
        'getPayload({ config, cron: testCron })',
        'getPayload({ config, configPath, cron: testCron })',
        file,
      )
      changed = replaceOnce(
        changed,
        'async ({ config, testCron }, use)',
        'async ({ config, configPath, testCron }, use)',
        file,
      )
      changed = replaceOnce(
        changed,
        "import { runCLICommand } from '../shared/runCLICommand.js'",
        `import { runCLICommand } from ${overlay('cli.ts')}; import { recordRows } from ${overlay('rows.ts')}`,
        file,
      )
      changed = replaceOnce(
        changed,
        '    await use(payloadInstance)\n',
        '    await use(payloadInstance)\n    await recordRows()\n',
        file,
      )
    }

    if (file === 'lexical-mdx/int.spec.ts') {
      changed = replaceOnce(changed, "'./mdx/hooks.js'", overlay('mdx.ts'), file)
    }

    const withoutGetPayload = changed.replace(
      /import \{([^}]*)\} from 'payload'/g,
      (statement, names: string) => {
        const list = names.split(',').map((name) => name.trim())
        if (statement.startsWith('import type') || !list.includes('getPayload')) {
          return statement
        }
        const others = list.filter((name) => name && name !== 'getPayload').join(', ')
        return `import { ${others} } from 'payload'; import { getPayload } from ${overlay('payload.ts')}`
      },
    )

    return withoutGetPayload === code ? undefined : withoutGetPayload
  },
})
