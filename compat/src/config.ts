import { Glob } from 'bun'
import { existsSync } from 'node:fs'
import { mkdir, readFile } from 'node:fs/promises'
import path from 'node:path'

import { compatDir, payloadDir, resultsDir } from './checkout.ts'
import { environment, portedApps } from './suites.ts'

const ignored = new Set(['_sanitized'])

const hasOnly = (value: any, key: string) => isObject(value) && Object.keys(value).join() === key

const exclusions: { path: RegExp; reason: string; when?: (expected: any, actual: any) => boolean }[] = [
  {
    path: /^\.(cli|telemetry|secret|previousSecrets|email|sharp|bin|onInit|plugins|editor)\b/,
    reason: 'belongs to the Node process, or is set by the program that serves the app',
  },
  {
    path: /^\.(db|kv|admin\.importMap|hooks\.afterHotReload|graphQL\.(queries|mutations|validationRules))\b/,
    reason: 'works differently in Cargohold, or holds only functions',
  },
  {
    path: /^\.(graphQL\.schemaOutputFile|typescript\.outputFile)$/,
    reason: 'the default is a path on this machine',
  },
  {
    path: /^\.upload\.transformers\[[^\]]+\]\.init$/,
    reason: 'the saved config already has the changes that this function makes',
  },
  {
    path: /^\.localization\.(localeCodes|locales\[\w+\]\.toString)$/,
    reason: 'is computed from the list of locales',
  },
  {
    path: /^\.jobs\.(enabled|hasConcurrency|scheduling)$/,
    reason: 'is computed from the tasks and workflows',
  },
  {
    path: /\.(fileOperations|uploadInstructions)$/,
    reason: 'lists the storage functions of the adapter',
  },
  {
    path: /^\.i18n\.supportedLanguages\.[\w-]+\.translations$/,
    reason: 'the saved config leaves the texts of Payload out',
  },
  {
    path: /^\.i18n\.translations\.[\w-]+\.lexical$/,
    reason: 'the editor adds its own texts',
  },
  {
    path: /^\.i18n\.translations(\.[\w-]+)?$/,
    reason: 'the editor adds its own texts',
    when: (expected, actual) =>
      isEmpty(actual) &&
      (hasOnly(expected, 'lexical') ||
        Object.values(expected).every((texts) => hasOnly(texts, 'lexical'))),
  },
  {
    path: /^\.collections\[[^\]]+\]\.hooks\.beforeRead$/,
    reason: 'Payload adds a function for files that version 3 uploaded',
  },
  {
    path: /\.(getForeignPath|localizedPath)$/,
    reason: 'is a function there and a path with a placeholder here',
  },
  { path: /\.customIDType$/, reason: 'Payload sets it later, at the start' },
  {
    path: /\.field(s\[[^\]]*\])?\.targetField$/,
    reason: 'is kept with the flattened fields and with the collection',
  },
  {
    path: /\.custom$/,
    reason: 'is an option of the slug field here',
    when: (expected, actual) => isEmpty(actual) && hasOnly(expected, 'slugify'),
  },
  {
    path: /\.(validate|access(\.\w+)?)$/,
    reason: 'is the default function',
    when: (expected, actual) => isEmpty(actual) || isEmpty(expected),
  },
]

const dataOnly: { app: RegExp; path: RegExp; reason: string }[] = [
  {
    app: /^fields\//,
    path: /(\.supportedTimezones|_tz\]\.(options|admin(\.\w+)?)|\.timezone\.override)$/,
    reason: 'the app changes the time zones with functions',
  },
  {
    app: /^(plugin-import-export|queues)\//,
    path: /(^\.collections\[payload-jobs\]\.admin\.\w+|\.jobsCollectionOverrides|\[(excludedCollections|relatedCollection)\]\.options)$/,
    reason: 'the app changes the jobs collection with a function',
  },
  {
    app: /^upload-transformers\//,
    path: /\.properties\.watermark$/,
    reason: 'a transformer of the app adds it',
  },
  {
    app: /^lexical\//,
    path: /^\.blocks\[relationship\w*Block\]\..*\.filterOptions$/,
    reason: 'the editor adds it',
  },
  {
    app: /^(graphql|localization)\//,
    path: /^\.globals\[(hidden-global|publication-[\w-]+)\]\.(f|flattenedF)ields(\[updatedAt\]\.index)?$/,
    reason: 'the app uses one list of fields twice, and Payload adds its own fields to that list',
  },
  {
    app: /^query-presets\//,
    path: /^\.queryPresets\.constraints\.\w+\[0\]\.fields\[roles\]\.label$/,
    reason: 'Payload changes the fields of the app, Cargohold changes a copy',
  },
]

const portedOnly: typeof dataOnly = [
  {
    app: /^trailing-slash\//,
    path: /^(\.|line \d+ of the GraphQL schema)/,
    reason: 'Payload starts this app without its settings, because its config is written for an older test helper',
  },
  {
    app: /^admin\//,
    path: /\.views\.edit\.api\.tab\.condition$/,
    reason: 'a function that always says no is the setting `false`',
  },
  {
    app: /^joins\//,
    path: /\.custom\.useCaseInsensitiveComparison$/,
    reason: 'the app keeps a function in its own data',
  },
  {
    app: /^collections-graphql\//,
    path: /^\.graphQL\.typeDefinitions$/,
    reason: 'Payload describes types of the app with JavaScript objects, Cargohold with text',
  },
  {
    app: /^field-error-states\//,
    path: /^\.collections\[uploads\]\.upload\.staticDir$/,
    reason: 'the app takes the folder where the tests start',
  },
  {
    app: /^plugin-mcp\//,
    path: /^line \d+ of the GraphQL schema/,
    reason: 'a helper of the app gives every field a rule for reading, in Payload only when the app starts',
  },
]

const withoutTypes: { app: RegExp; reason: string }[] = [
  { app: /^(fields|plugin-ecommerce|types)\//, reason: 'the app changes its types with functions' },
  { app: /^(plugin-import-export|queues)\//, reason: 'the app changes the jobs collection with a function' },
  { app: /^storage-[\w-]+\//, reason: 'the storage adapter adds the upload sessions' },
  { app: /^upload-transformers\//, reason: 'a transformer of the app adds a field' },
  { app: /^localization\//, reason: 'the app uses one list of fields twice' },
]

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

const isEmpty = (value: unknown): boolean =>
  value === undefined ||
  value === null ||
  value === false ||
  value === '' ||
  (Array.isArray(value) && !value.length) ||
  (isObject(value) && Object.values(value).every(isEmpty))

const adapterName = (value: Record<string, unknown>) => value.$adapter ?? value.slug ?? value.name

const nameOf = (item: any) =>
  (typeof item === 'string' ? item : undefined) ??
  item?.slug ??
  item?.name ??
  item?.$adapter ??
  (item?.path && `${item.method} ${item.path}`) ??
  (item?.type === 'tab' ? undefined : item?.type)

const compareEndpoints = (expected: any[], actual: any[], path: string) => {
  const there = expected.map(nameOf)
  let position = 0
  for (const endpoint of actual.map(nameOf)) {
    position = there.indexOf(endpoint, position) + 1
    if (!position) {
      return [`${path}: ${show(endpoint)} is not in Payload, or comes earlier`]
    }
  }
  return []
}

const show = (value: unknown) => {
  const text = JSON.stringify(value) ?? 'nothing'
  return text.length > 160 ? `${text.slice(0, 160)}...` : text
}

const isExcluded = (expected: unknown, actual: unknown, path: string, app: string) =>
  exclusions.some((one) => one.path.test(path) && (one.when?.(expected, actual) ?? true)) ||
  dataOnly.some((one) => one.app.test(app) && one.path.test(path))

const uploadSessions = (collection: any) => collection.slug === 'payload-upload-sessions'

export const compareConfigs = (
  expected: unknown,
  actual: unknown,
  app = '',
  path = '',
): string[] => {
  if (expected === actual || (isEmpty(expected) && isEmpty(actual))) {
    return []
  }
  if (isExcluded(expected, actual, path, app)) {
    return []
  }
  const compare = (key: string, there: unknown, here: unknown) =>
    compareConfigs(there, here, app, `${path}${key}`)
  if (path.endsWith('.endpoints')) {
    return compareEndpoints((expected || []) as any[], (actual || []) as any[], path)
  }
  if (Array.isArray(expected) && Array.isArray(actual)) {
    if (path === '.collections' && app && expected.some(uploadSessions)) {
      return compare('', expected.filter((one) => !uploadSessions(one)), actual)
    }
    const [there, here] = [expected.map(nameOf), actual.map(nameOf)]
    if (expected.length !== actual.length || JSON.stringify(there) !== JSON.stringify(here)) {
      return [`${path}: ${show(there)} in Payload, ${show(here)} here`]
    }
    return expected.flatMap((item, index) =>
      compare(`[${nameOf(item) ?? index}]`, item, actual[index]),
    )
  }
  if (Array.isArray(actual) && actual.length === 1 && expected && !isObject(expected)) {
    return compare('', expected, actual[0])
  }
  if (typeof expected === 'number' && isObject(actual) && actual.attempts === expected) {
    return []
  }
  if (path.endsWith('.handler') && expected && isObject(actual) && actual.$function) {
    return []
  }
  if (expected === true && typeof actual === 'object' && isEmpty(actual)) {
    return []
  }
  if (path.endsWith('.hooks') && actual === undefined) {
    return compare('', expected, {})
  }
  if (isObject(actual) && actual.flattenedBlocks) {
    return compare('', expected, {
      ...actual,
      blocks: actual.flattenedBlocks,
      flattenedBlocks: undefined,
    })
  }
  if (isObject(expected) && typeof actual === 'string' && expected.$date === actual) {
    return []
  }
  if (isObject(expected) && isObject(actual)) {
    if (expected.$function && (actual.$function || actual.$adapter || actual.key)) {
      return []
    }
    if (actual.$adapter && adapterName(expected) === actual.$adapter) {
      return []
    }
    return [...new Set([...Object.keys(expected), ...Object.keys(actual)])]
      .filter((key) => !ignored.has(key) && !(key === 'type' && actual.type === 'tab'))
      .flatMap((key) => compare(`.${key}`, expected[key], actual[key]))
  }
  return [`${path}: ${show(expected)} in Payload, ${show(actual)} here`]
}

const operationsInCode = /^(collections|custom)-graphql$/

const otherSchemas: { app: RegExp; reason: string }[] = [
  { app: /^fields(\/config\.blockreferences)?$/, reason: 'the app changes the time zones with functions' },
  { app: /^localization$/, reason: 'the app uses one list of fields twice, and Payload adds its own fields to that list' },
]

export const compareSchemas = (expected: string, actual = ''): string[] => {
  const [there, here] = [expected.trimEnd().split('\n'), actual.trimEnd().split('\n')]
  const line = there.findIndex((text, index) => text !== here[index])
  if (line < 0 && there.length === here.length) {
    return []
  }
  const at = line < 0 ? there.length : line
  return [`line ${at + 1} of the GraphQL schema: ${show(there[at])} in Payload, ${show(here[at])} here`]
}

const inFolder = (finished: unknown, app: string) => {
  const folder = path.join(payloadDir, 'test', app.split('/')[0]!)
  return JSON.parse(JSON.stringify(finished).replaceAll(`"${folder}/`, '"'))
}

const appOf = (file: string) => file.replace(/\.ts$/, '').replace(/\/config$/, '')

export const findConfigs = async () => {
  const cwd = path.join(payloadDir, 'test')
  const files: string[] = []
  for await (const file of new Glob('**/*config*.ts').scan({ cwd })) {
    if (/^(__\w+|create-payload-app|evals)\/|node_modules|\.spec\.ts$/.test(file)) {
      continue
    }
    const source = await readFile(path.join(cwd, file), 'utf8')
    if (source.includes('export default') && /build\w*Config\w*\(/.test(source)) {
      files.push(file)
    }
  }
  return files.sort()
}

const runNode = async (script: string, ...args: string[]) => {
  const child = Bun.spawn(['node', '--import', 'tsx', `test/__cargohold/${script}`, ...args], {
    cwd: payloadDir,
    env: { ...process.env, ...environment, PAYLOAD_DATABASE: 'postgres' },
    stderr: 'pipe',
    stdout: 'ignore',
  })
  const error = await new Response(child.stderr).text()
  if (await child.exited) {
    throw new Error(error.trim().split('\n').slice(0, 5).join(' '))
  }
}

const firstDifference = (expected: any, actual: any, path: string): string[] => {
  if (JSON.stringify(expected) === JSON.stringify(actual)) {
    return []
  }
  if (typeof expected === 'string' && typeof actual === 'string' && expected.includes('\n')) {
    const [there, here] = [expected.split('\n'), actual.split('\n')]
    const line = there.findIndex((text, index) => text !== here[index])
    return firstDifference(there[line], here[line], `${path}:${line + 1}`)
  }
  if (typeof expected === 'object' && typeof actual === 'object' && expected && actual) {
    const [there, here] = [Object.keys(expected), Object.keys(actual)]
    return there.join() === here.join()
      ? there.flatMap((key) => firstDifference(expected[key], actual[key], `${path}.${key}`)).slice(0, 1)
      : [`${path}: the keys ${show(there)} in Payload, ${show(here)} here`]
  }
  return [`${path}: ${show(expected)} in Payload, ${show(actual)} here`]
}

const compareTypes = (expected: any, actual: any) =>
  actual.error
    ? [`payload-types.ts: ${actual.error}`]
    : [
        ...firstDifference(expected.text, actual.text, 'payload-types.ts'),
        ...firstDifference(expected.inputs, actual.inputs, 'input schemas'),
      ]

const withoutOverrides = (value: any, hasTypes: boolean): any => {
  if (Array.isArray(value)) {
    return value.map((item) => withoutOverrides(item, hasTypes))
  }
  if (!isObject(value)) {
    return value
  }
  const isOverride = ([key, item]: [string, any]) =>
    key === 'jobsCollectionOverrides' ||
    (key === 'override' && item?.$function) ||
    (hasTypes && key === 'editor' && isObject(item))
  return Object.fromEntries(
    Object.entries(value)
      .filter((entry) => !isOverride(entry))
      .map(([key, item]) => [key, withoutOverrides(item, hasTypes)]),
  )
}

const runTestApp = async (args: string[], input = ''): Promise<any> => {
  const child = Bun.spawn([process.env.CARGOHOLD_TESTAPP!, ...args], {
    env: { ...process.env, PAYLOAD_DATABASE: 'postgres' },
    stderr: 'pipe',
    stdin: new Blob([input]),
    stdout: 'pipe',
  })
  const [answer, error] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
  ])
  if (!answer) {
    return { error: error.trim() || 'no answer' }
  }
  return JSON.parse(answer)
}

const recorded = [
  ['wrong-configs.ts', '../crates/app/tests/wrong-configs.json'],
  ['input.ts', '../crates/app/tests/input.json'],
  ['schemas.ts', '../crates/fields/tests/schemas.json'],
] as const

export const checkRecorded = async () => {
  await mkdir(resultsDir, { recursive: true })
  const problems = recorded.map(async ([script, file]) => {
    const output = path.join(resultsDir, path.basename(file))
    await runNode(script, path.join(compatDir, file), output)
    const [known, now] = await Promise.all(
      [path.join(compatDir, file), output].map(async (file) => JSON.parse(await readFile(file, 'utf8'))),
    )
    return firstDifference(now, known, path.basename(file))
  })
  const copies = ['cli', 'plugins'].map(async (name) => {
    const update = Bun.spawn(['bun', path.join(compatDir, `../crates/${name}/update.ts`), '--check'], {
      env: { ...process.env, PAYLOAD_CHECKOUT: payloadDir },
      stderr: 'pipe',
    })
    const message = await new Response(update.stderr).text()
    return (await update.exited) ? [message.trim()] : []
  })
  return (await Promise.all([...problems, ...copies])).flat()
}

export const startPortedApps = async () => {
  const waiting = [...(await portedApps())]
  const errors = new Map<string, string>()
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      for (let app; (app = waiting.shift()); ) {
        const { error } = await runTestApp([app, '--config'])
        if (error && !error.includes('is not implemented yet')) {
          errors.set(app, error)
        }
      }
    }),
  )
  return errors
}

export const compareApps = async (
  files: string[],
  { checkPorted, isSaved, jobs }: { checkPorted: boolean; isSaved: boolean; jobs: number },
) => {
  const ported = checkPorted ? await portedApps() : new Set<string>()
  const waiting = files.filter((file) => !checkPorted || ported.has(appOf(file)))
  const differences = new Map<string, string[]>()
  const check = async (file: string) => {
    const app = appOf(file)
    const output = path.join(resultsDir, 'configs', `${app.replaceAll('/', '+')}.json`)
    if (!isSaved || !existsSync(output)) {
      await runNode('config.ts', path.join(payloadDir, 'test', file), output)
    }
    const { editors, finished, input, schema, schemaError, types } = JSON.parse(await readFile(output, 'utf8'))
    const hasTypes = !checkPorted && !withoutTypes.some((one) => one.app.test(file))
    const data = {
      config: withoutOverrides({ ...input, plugins: [] }, hasTypes),
      editors: hasTypes ? types.editors : null,
    }
    const answer = checkPorted
      ? await runTestApp([app, '--config'])
      : await runTestApp(['--sanitize'], JSON.stringify(data))
    if (answer.error) {
      return [answer.error]
    }
    const differences = compareConfigs(checkPorted ? inFolder(finished, app) : finished, answer.finished, file)
    if (checkPorted) {
      differences.unshift(...compareConfigs(editors, answer.editors, file, '.editors'))
    }
    if (hasTypes) {
      differences.push(...compareTypes(types, answer.types))
    }
    if (schemaError && !schemaError.endsWith(answer.schemaError)) {
      differences.push(`GraphQL schema: ${show(schemaError)} in Payload, ${show(answer.schemaError)} here`)
    }
    if (schemaError || otherSchemas.some((one) => one.app.test(app))) {
      return differences
    }
    const own = operationsInCode.test(app) ? await runTestApp([app, '--config']) : answer
    return [...differences, ...compareSchemas(schema, own.schema)]
  }
  await Promise.all(
    Array.from({ length: jobs }, async () => {
      for (let file; (file = waiting.shift()); ) {
        const found = await check(file).catch((error: Error) => [error.message])
        const known = checkPorted ? portedOnly.filter((one) => one.app.test(file)) : []
        const isKnown = (difference: string) => known.some((one) => one.path.test(difference.split(': ')[0]!))
        differences.set(appOf(file), found.filter((difference) => !isKnown(difference)))
      }
    }),
  )
  return differences
}
