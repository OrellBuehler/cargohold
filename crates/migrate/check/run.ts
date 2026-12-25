import { $ } from 'bun'
import { readdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'

import { fetchPayload, payloadDir, repositoryDir } from '../../../compat/src/checkout.ts'
import { loadDrizzleKit, resetAnswers } from './drizzle.ts'
import { createDatabase, findPushCases } from './push.ts'
import { changeSnapshot, createRandom, randomSnapshot } from './random.ts'
import { findRowIdCases, findVersion3Case } from './row-ids.ts'

const usage = `bun crates/migrate/check/run.ts <command>

  changes [count] [seed]   compare the SQL for random changes with the SQL drizzle-kit writes
  configs                  the same for the tables of Payload's test configs, saved by
                           bun crates/storage-check/run.ts schema
  push [count] [seed]      compare random changes to the tables of a real database
  push-configs [count]     the same for the tables of Payload's test configs
  row-ids                  compare the plans for row IDs with Payload's, for the same tables
  version-3                bring the database of Payload's own version 3 app up to date
  fixture                  write the cases that cargo test checks`

const [command, count, firstSeed] = process.argv.slice(2)
const { generateMigration, pushSchema } = await loadDrizzleKit()

const findCases = async (total: number, first: number, bases?: any[]) => {
  const cases: string[] = []
  for (let seed = first; seed < first + total; seed++) {
    const random = createRandom(seed)
    const withExtras = random.chance(0.4)
    const before = bases ? bases[seed % bases.length] : randomSnapshot(random, 'before')
    const after =
      bases && random.chance(0.2) ? random.pick(bases) : changeSnapshot(random, before, withExtras)
    const [from, to] = random.chance(0.5) ? [before, after] : [after, before]
    resetAnswers()
    const { log } = console
    console.log = () => {}
    const sql = await generateMigration(from, to).catch((error: Error) => error)
    console.log = log
    if (Array.isArray(sql)) cases.push(JSON.stringify({ after: to, before: from, seed, sql }))
    else console.log(`${seed}: ${sql.message}`)
  }
  return `${cases.join('\n')}\n`
}

const readBases = async () => {
  const dumps = path.join(payloadDir, '.storage-check/schemas')
  const files = (await readdir(dumps)).map((file) => path.join(dumps, file))
  const read = files.map(async (file) => JSON.parse(await readFile(file, 'utf8')).snapshot)
  return (await Promise.all(read)).filter(Boolean)
}

const test = async (file: string, name = 'drizzle_kit', env = {}) => {
  const { exitCode } = await $`cargo test -q -p cargohold-migrate --test ${name} drizzle_kit -- --nocapture`
    .cwd(repositoryDir)
    .env({ ...process.env, DRIZZLE_KIT_CASES: file, ...env })
    .nothrow()
  process.exit(exitCode)
}

switch (command) {
  case 'changes': {
    await fetchPayload()
    const file = path.join(payloadDir, '.migrate-check/cases.jsonl')
    await writeFile(file, await findCases(Number(count ?? 5000), Number(firstSeed ?? 1)))
    await test(file)
    break
  }
  case 'configs': {
    const bases = await readBases()
    const file = path.join(payloadDir, '.migrate-check/configs.jsonl')
    await writeFile(file, await findCases(bases.length, 0, bases))
    await test(file)
    break
  }
  case 'row-ids': {
    const file = path.join(payloadDir, '.migrate-check/row-ids.jsonl')
    await writeFile(file, await findRowIdCases(createRandom, await readBases(), generateMigration))
    await test(file, 'row_ids')
    break
  }
  case 'version-3': {
    const file = path.join(payloadDir, '.migrate-check/version-3.jsonl')
    await writeFile(file, await findVersion3Case(generateMigration))
    await test(file, 'row_ids', { DATABASE_URL: await createDatabase() })
    break
  }
  case 'push':
  case 'push-configs': {
    await fetchPayload()
    const file = path.join(payloadDir, '.migrate-check/push.jsonl')
    const bases = command === 'push' ? [] : await readBases()
    const { cases, url } = await findPushCases(
      { generateMigration, pushSchema },
      Number(count ?? (bases.length || 100)),
      Number(firstSeed ?? 1),
      bases,
    )
    await writeFile(file, cases)
    await test(file, 'push', { DATABASE_URL: url })
    break
  }
  case 'fixture':
    await writeFile(
      path.join(repositoryDir, 'crates/migrate/tests/drizzle-kit.jsonl'),
      await findCases(80, 1),
    )
    break
  default:
    console.log(usage)
    process.exit(command ? 1 : 0)
}
