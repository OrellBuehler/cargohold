import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'

const [casesFile, outputFile] = process.argv.slice(2) as [string, string]
process.chdir(path.resolve(import.meta.dirname, '..'))
const { fromJSONSchema } = await import('../../packages/payload/node_modules/zod/index.js')

const simplify = (issues: any[]): any[] =>
  issues.map(({ errors, message, path }) => ({ message, path, ...(errors ? { errors: errors.map(simplify) } : {}) }))

const check = (schema: any, input: unknown) => {
  try {
    const { data, error } = fromJSONSchema(schema).safeParse(input)
    return error ? { issues: simplify(error.issues) } : { data }
  } catch (error: any) {
    return { error: error.message }
  }
}

const cases = JSON.parse(await readFile(casesFile, 'utf8'))
for (const one of cases) {
  one.answers = one.answers.map(([input]: [unknown]) => [input, check(one.schema, input)])
}
await writeFile(outputFile, `${JSON.stringify(cases, null, 2)}\n`)
