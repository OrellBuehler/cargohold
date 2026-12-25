import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import path from 'node:path'

import { payloadDir } from '../../../compat/src/checkout.ts'

let answers = 0

export const resetAnswers = () => {
  answers = 0
}

const answer = async (question: any) => {
  const { items } = question.state ?? question.data
  const index = items.length > 1 ? answers++ % items.length : 0
  return { data: items[index], status: 'submitted' }
}

export const loadDrizzleKit = async () => {
  const source = await readFile(path.join(payloadDir, 'node_modules/drizzle-kit/api.js'), 'utf8')
  const patched = source
    .replace(/\(0, import_hanji2\.render\)\(/g, 'globalThis.answerDrizzleKit(')
    .replace('const cur = generateDrizzleJson(imports);', 'const cur = imports;')
    .replace('drizzleInstance.execute(sql3.raw(query))', 'drizzleInstance.query(query)')
    .replace("('r', 'v', 'm') \n    ${where === \"\" ? \"\" : ` AND ${where}`};", (sql) =>
      sql.replace(/;$/, ' ORDER BY c.oid;'),
    )
    .replace(/new ProgressView\(/g, '((..._) => null)(')
    .replace('(0, import_hanji3.renderWithTask)(', '((_, task) => task)(')
    .replace('(0, import_hanji5.render)(', '(() => ({ data: { index: 0 } }))(')
  const file = path.join(payloadDir, '.migrate-check/api.cjs')
  await mkdir(path.dirname(file), { recursive: true })
  await writeFile(file, patched)
  Object.assign(globalThis, { answerDrizzleKit: answer })
  const log = console.log
  console.log = () => {}
  const loaded = createRequire(import.meta.url)(file)
  console.log = log
  return loaded
}
