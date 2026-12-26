import { Glob, TOML } from 'bun'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import path from 'node:path'

import { compatDir, repositoryDir } from './checkout.ts'
import type { Purpose } from './random.ts'

export type Exclusion = { reason: string; tests: string[] }

export type PassList = { area: string; database: string; lines: string[]; tests: string[] }

const lines = async (file: string) =>
  (await readFile(file, 'utf8')).split('\n').filter((line) => line.trim())

const byBytes = (a: string, b: string) => Buffer.compare(Buffer.from(a), Buffer.from(b))

export const suiteOf = (test: string) => test.split('/')[0]!

export const readReference = async (database: string) => {
  const root = path.join(compatDir, 'reference', database)
  await mkdir(root, { recursive: true })
  const tests = new Set<string>()
  for await (const file of new Glob('*.txt').scan({ cwd: root })) {
    for (const line of await lines(path.join(root, file))) {
      tests.add(line)
    }
  }
  return tests
}

export const writeReference = async (database: string, suite: string, tests: string[]) => {
  const file = path.join(compatDir, 'reference', database, `${suite}.txt`)
  await Bun.write(file, tests.sort(byBytes).join('\n') + '\n')
}

export const writeSkipped = async (database: string, suites: Set<string>, tests: string[]) => {
  const file = path.join(compatDir, 'reference', `${database}.skipped.txt`)
  const others = (await lines(file).catch(() => [])).filter(
    (line) => !line.startsWith('#') && !suites.has(suiteOf(line)),
  )
  const header = `# Payload skips these on ${database}: they are written for another database, or marked todo or skip.`
  await Bun.write(file, [header, ...[...others, ...tests].sort(byBytes)].join('\n') + '\n')
}

export const readUnreachable = async (database: string) => {
  const root = path.join(compatDir, 'unreachable', database)
  await mkdir(root, { recursive: true })
  const tests = new Map<string, string>()
  for await (const file of new Glob('*.txt').scan({ cwd: root })) {
    let reason = ''
    for (const line of await lines(path.join(root, file))) {
      if (line.startsWith('# ')) {
        reason = line.slice(2)
      } else {
        tests.set(line, reason)
      }
    }
  }
  return tests
}

export const writeUnreachable = async (
  database: string,
  suite: string,
  tests: Array<{ id: string; reason: string }>,
) => {
  const file = path.join(compatDir, 'unreachable', database, `${suite}.txt`)
  await rm(file, { force: true })
  if (tests.length) {
    const groups = Map.groupBy(tests, ({ reason }) => reason)
    const blocks = [...groups.keys()]
      .sort(byBytes)
      .map((reason) => [`# ${reason}`, ...groups.get(reason)!.map(({ id }) => id).sort(byBytes)])
    await Bun.write(file, blocks.map((block) => block.join('\n')).join('\n\n') + '\n')
  }
}

export const readExclusions = async (database: string) => {
  const file = TOML.parse(await readFile(path.join(compatDir, 'excluded.toml'), 'utf8')) as Record<
    string,
    Exclusion[]
  >
  const exclusions = file[database] ?? []
  for (const { reason, tests } of exclusions) {
    if (!reason || !tests?.length) {
      throw new Error('Every entry in excluded.toml needs a reason and tests')
    }
  }
  return exclusions
}

export const readRandomRules = async (database: string) => {
  const file = TOML.parse(await readFile(path.join(compatDir, 'random.toml'), 'utf8')) as {
    excluded: { apps: string[]; databases?: string[]; reason: string }[]
    on_purpose: Purpose[]
  }
  const counts = ({ databases }: { databases?: string[] }) => databases?.includes(database) ?? true
  return {
    exclusions: new Map(file.excluded.filter(counts).flatMap(({ apps, reason }) => apps.map((app) => [app, reason]))),
    purposes: file.on_purpose.filter(counts),
  }
}

export const matches = (pattern: string, test: string) =>
  pattern === test || (pattern.endsWith('*') && test.startsWith(pattern.slice(0, -1)))

export const readPassLists = async () => {
  const root = path.join(compatDir, 'pass')
  await mkdir(root, { recursive: true })
  const lists: PassList[] = []
  for await (const file of new Glob('*.txt').scan({ cwd: root })) {
    const all = await lines(path.join(root, file))
    lists.push({
      area: path.basename(file, '.txt'),
      database: all[0]?.match(/^#\s*database:\s*(\S+)/)?.[1] ?? 'postgres',
      lines: all,
      tests: all.filter((line) => !line.startsWith('#')),
    })
  }
  return lists.sort((a, b) => byBytes(a.area, b.area))
}

export const writePassList = async ({ area, lines: all }: PassList, added: string[]) => {
  const comments = all.filter((line) => line.startsWith('#'))
  const tests = [...new Set([...all.filter((line) => !line.startsWith('#')), ...added])]
  await writeFile(
    path.join(compatDir, 'pass', `${area}.txt`),
    [...comments, ...tests.sort(byBytes)].join('\n') + '\n',
  )
}

export const readAreas = async () => {
  const page = await readFile(path.join(repositoryDir, 'docs/compatibility.md'), 'utf8')
  const owners = new Map<string, string>()
  for (const [, suite, area] of page.matchAll(/^\| `([\w-]+)` \| \[[^\]]+\]\(areas\/([\w-]+)\.md\)/gm)) {
    owners.set(suite!, area!)
  }
  const ignored = new Map<string, string>()
  const [, table = ''] = page.split('### Suites that do not count')
  for (const [, suite, reason] of table.matchAll(/^\| `([\w-]+)` \| (.+?) \|$/gm)) {
    ignored.set(suite!, reason!)
  }
  if (!owners.size || !ignored.size) {
    throw new Error('docs/compatibility.md no longer lists the suites the way this harness reads them')
  }
  return { ignored, owners }
}
