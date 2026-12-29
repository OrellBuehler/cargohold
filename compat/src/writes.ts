import path from 'node:path'

import { payloadDir } from './checkout.ts'
import { askMutation, type Part, print, smaller as smallerParts, withoutOrder } from './graphql.ts'
import {
  type Collection,
  compareAnswers,
  type Difference,
  documentFor,
  type Field,
  generator,
  hasFailed,
  type Purpose,
  purposeOf,
  type Random,
  withServers,
} from './random.ts'
import type { Answer } from './server.ts'

type Data = Record<string, unknown>

type Place = (number | string)[]

const accountKinds = [
  'login',
  'me',
  'refresh-token',
  'logout',
  'unlock',
  'forgot-password',
  'reset-password',
  'verify',
  'api-key',
] as const

type AccountKind = (typeof accountKinds)[number]

const isAccount = (kind: Kind): kind is AccountKind => accountKinds.includes(kind as AccountKind)

type Kind =
  | 'access'
  | 'create'
  | 'delete'
  | 'duplicate'
  | 'read'
  | 'restore'
  | 'update'
  | 'update global'
  | 'update many'
  | 'validate'
  | AccountKind

type Upload = { file: string; name: string }

type Step = { data?: Data; kind: Kind; mutation?: Part[]; query: string[]; upload?: Upload }

type Case = { collection: Collection; steps: Step[] }

const wrong = [null, '', 'x', '0', 0, -1, 1.5, true, false, [], [null], ['x'], {}, { x: 1 }, 'x'.repeat(300), '2020-13-01']

const files = ['image.png', 'test-image.jpg', 'small.png', 'non-animated.webp', 'image.svg', 'corrupt.svg', 'audio.mp3', 'fake-pdf.pdf', 'image-as-pdf.pdf', 'test.html']

const uploadOf = (random: Random): Upload => {
  const file = random.pick([...files.slice(0, 3), ...files])
  return { file, name: random.pick([file, file, file, 'ünï file (1).PNG', '../up.png', 'no-ending', 'a.b.jpg', '.png']) }
}

const cropOf = (random: Random) => ({
  height: random.pick([10, 50, 100, 1000]),
  width: random.pick([10, 50, 100, 33.3]),
  x: random.pick([0, 0, 10, 90, -5]),
  y: random.pick([0, 0, 20, 'x']),
})

const pointOf = (random: Random) => ({ x: random.pick([0, 10, 50, 100, 120]), y: random.pick([0, 33.3, 50, 90]) })

const editOf = (random: Random) => {
  const part = (name: string, value: object) =>
    Object.entries(value)
      .map(([key, one]) => `uploadEdits[${name}][${key}]=${one}`)
      .join('&')
  return random.pick([
    () => `${part('crop', cropOf(random))}&uploadEdits[crop][unit]=%25`,
    () => part('focalPoint', pointOf(random)),
    () => 'uploadEdits[widthInPixels]=20&uploadEdits[heightInPixels]=30',
  ])()
}

const transformsOf = (random: Random) =>
  random.pick([
    () => ({ _transforms: { crop: { ...cropOf(random), unit: random.pick(['px', '%', undefined]) } } }),
    () => ({ _transforms: { focalPoint: pointOf(random) } }),
    () => ({ _transforms: random.pick(wrong) }),
    () => ({ focalX: random.pick([0, 10, 50, '20', null]), focalY: random.pick([0, 33.3, 50]) }),
  ])()

const describedByFile = /^(_transforms|filename|filesize|focal[XY]|height|mimeType|sizes|thumbnailURL|url|width)$/

export const richText = (random: Random, ids: Map<string, unknown[]>) => {
  const text = () => ({
    detail: 0,
    format: random.pick([0, 0, 1, 2, 3, 16]),
    mode: 'normal',
    style: '',
    text: random.pick(['alpha', 'Beta ', ' <b>', 'ünï', '']),
    type: 'text',
    version: 1,
  })
  const element = (type: string, children: object[], more: object = {}) => ({
    children,
    direction: random.pick(['ltr', null]),
    format: '',
    indent: 0,
    type,
    version: 1,
    ...more,
  })
  const reference = () => {
    const relationTo = random.pick([...ids.keys(), 'nope'])
    return { relationTo, value: random.pick(ids.get(relationTo) ?? [null]) }
  }
  const link = () => {
    const isInternal = random.chance(0.5)
    const fields = {
      doc: isInternal ? reference() : null,
      linkType: isInternal ? 'internal' : 'custom',
      newTab: random.chance(0.5),
      url: random.pick(['https://example.com', '/a b', 'example.com', '', 'javascript:x']),
    }
    return element('link', [text()], { fields, id: `link-${random.below(1e6)}`, version: 3 })
  }
  const inline = () =>
    Array.from({ length: random.below(4) }, () =>
      random.pick([text, text, text, link, () => ({ type: 'linebreak', version: 1 })])(),
    )
  const blocks = [
    () => element('paragraph', inline(), { textFormat: 0, textStyle: '' }),
    () => element('heading', inline(), { tag: random.pick(['h1', 'h2', 'h4', 'h9']) }),
    () => element('quote', inline()),
    () => {
      const listType = random.pick(['bullet', 'number', 'check'])
      const items = Array.from({ length: 1 + random.below(2) }, (_, index) =>
        element('listitem', inline(), { value: index + 1, ...(listType === 'check' ? { checked: random.chance(0.5) } : {}) }),
      )
      return element('list', items, { listType, start: 1, tag: listType === 'number' ? 'ol' : 'ul' })
    },
    () => ({ type: 'horizontalrule', version: 1 }),
    () => ({ ...reference(), format: '', type: 'relationship', version: 2 }),
    () => ({ ...reference(), fields: null, format: '', id: `upload-${random.below(1e6)}`, type: 'upload', version: 3 }),
  ]
  return { root: element('root', Array.from({ length: random.below(4) }, () => random.pick(blocks)())) }
}

const placesOf = (value: unknown, at: Place = []): Place[] =>
  value && typeof value === 'object'
    ? Object.entries(value).flatMap(([key, inner]) => {
        const place = [...at, Array.isArray(value) ? Number(key) : key]
        return [place, ...placesOf(inner, place)]
      })
    : []

const change = (data: Data, place: Place, value?: { with: unknown }) => {
  const copy = structuredClone(data)
  const parent = place.slice(0, -1).reduce((inner: any, key) => inner[key], copy)
  const key = place.at(-1)!
  if (value) {
    parent[key] = value.with
  } else if (Array.isArray(parent)) {
    parent.splice(Number(key), 1)
  } else {
    delete parent[key]
  }
  return copy
}

const passwords = ['test', 'päss wörd', 'long'.repeat(30)]

const setByServer = /^(_verificationToken|apiKeyIndex|hash|lockUntil|loginAttempts|resetPassword\w+|salt|sessions)$/

const dataFor = (
  random: Random,
  { auth, fields = [], upload }: Collection,
  ids: Map<string, unknown[]>,
  isNew: boolean,
): Data => {
  const isAllowed = !auth || random.chance(0.1)
  const data = documentFor(
    random,
    fields.filter(({ name = '' }) => !(upload && describedByFile.test(name)) && (isAllowed || !setByServer.test(name))),
    ids,
  ) as Data
  if (!auth) {
    return data
  }
  if (data.email) {
    data.email = `user-${random.below(1e6)}@example.com`
  }
  if (data.username) {
    data.username = `user-${random.below(1e6)}`
  }
  if (data.apiKey) {
    data.apiKey = `key-${random.below(1e6)}`
  }
  if (random.chance(isNew ? 0.95 : 0.2)) {
    data.password = random.pick(passwords)
  }
  return data
}

export const caseFor = (
  random: Random,
  collections: Collection[],
  ids: Map<string, unknown[]>,
  locales: string[],
  mutate?: (random: Random, kind: string, collection: Collection) => Part[] | undefined,
): Case => {
  const collection = random.pick(collections)
  let account: Data = {}
  const dataOf = (isNew: boolean) => {
    const data = {
      ...dataFor(random, collection, ids, isNew),
      ...(collection.upload && random.chance(0.15) ? transformsOf(random) : {}),
    }
    const places = placesOf(data)
    if (!places.length || random.chance(0.8)) {
      return data
    }
    const place = random.pick(places)
    const values = place.join() === 'id' ? wrong.filter((value) => value !== 1.5) : wrong
    return change(data, place, { with: random.pick(values) })
  }
  const step = (kind: Kind): Step => {
    const mutation = !collection.upload && random.chance(0.2) && mutate?.(random, kind, collection)
    if (mutation) {
      return { kind, mutation, query: [] }
    }
    const query: string[] = []
    const add = (probability: number, key: string, values: string[]) => {
      if (random.chance(probability)) {
        query.push(`${key && `${key}=`}${random.pick(values)}`)
      }
    }
    add(0.4, 'depth', ['0', '1', '2'])
    add(collection.versions ? 0.4 : 0.03, 'draft', ['true', 'true', 'false'])
    if (locales.length) {
      add(0.3, 'locale', [...locales, ...locales, 'all'])
      add(0.05, 'fallback-locale', ['none', locales[0]!])
    }
    if (kind.startsWith('update')) {
      add(collection.versions ? 0.1 : 0, 'autosave', ['true'])
    }
    if (kind === 'read' || kind === 'delete') {
      add(collection.trash ? 0.5 : 0, 'trash', ['true'])
    }
    if (kind === 'api-key') {
      return { data: { apiKey: random.chance(0.8) ? account.apiKey : 'wrong' }, kind, query }
    }
    if (['login', 'unlock', 'forgot-password', 'reset-password'].includes(kind)) {
      const { email, username } = account
      const data: Data = username && (!email || random.chance(0.5)) ? { username } : { email }
      if (kind === 'login') {
        data.password = random.chance(0.7) ? account.password : 'wrong'
      }
      if (kind === 'reset-password') {
        data.password = random.pick([...passwords, ''])
        if (random.chance(0.2)) {
          data.token = 'wrong'
        } else {
          account = { ...account, password: data.password }
        }
      }
      return { data, kind, query }
    }
    if (kind === 'validate') {
      return { data: dataOf(false), kind, query }
    }
    if (kind !== 'create' && !kind.startsWith('update')) {
      return { kind, query }
    }
    if (collection.upload) {
      add(0.15, '', [editOf(random)])
    }
    const withFile = collection.upload && random.chance(kind === 'create' ? 0.95 : 0.4)
    const data = dataOf(kind === 'create')
    account = { ...account, ...data }
    return { data, kind, query, ...(withFile ? { upload: uploadOf(random) } : {}) }
  }
  const kinds: Kind[] = collection.isGlobal
    ? ['update global', 'update global', 'read', 'validate', 'access']
    : ['update', 'update', 'update', 'update many', 'duplicate', 'read', 'delete', 'validate', 'access']
  if (collection.versions) {
    kinds.push('restore')
  }
  if (collection.auth) {
    const { useAPIKey, verify } = collection.auth as { useAPIKey?: unknown; verify?: unknown }
    const isThere = (kind: Kind) => (kind !== 'api-key' || useAPIKey) && (kind !== 'verify' || verify)
    kinds.push('login', 'login', 'login', ...accountKinds.filter(isThere))
  }
  const later = Array.from({ length: random.below(4) }, () => step(random.pick(kinds)))
  return { collection, steps: [step(collection.isGlobal ? 'update global' : 'create'), ...later] }
}

const smaller = function* ({ collection, steps }: Case): Generator<Case> {
  for (let index = steps.length - 1; index > 0; index--) {
    yield { collection, steps: steps.toSpliced(index, 1) }
  }
  for (const [index, step] of steps.entries()) {
    for (const mutation of smallerParts(step.mutation ?? [])) {
      yield { collection, steps: steps.with(index, { ...step, mutation }) }
    }
    if (step.upload) {
      yield { collection, steps: steps.with(index, { ...step, upload: undefined }) }
      if (step.upload.name !== step.upload.file) {
        const upload = { ...step.upload, name: step.upload.file }
        yield { collection, steps: steps.with(index, { ...step, upload }) }
      }
    }
    for (const part of step.query) {
      yield { collection, steps: steps.with(index, { ...step, query: step.query.filter((one) => one !== part) }) }
    }
    for (const place of placesOf(step.data ?? {}).sort((a, b) => a.length - b.length)) {
      yield { collection, steps: steps.with(index, { ...step, data: change(step.data!, place) }) }
    }
  }
}

const show = ({ collection, steps }: Case) =>
  steps
    .map(({ data, kind, mutation, query, upload }) =>
      [
        kind,
        query.length ? `${collection.slug}?${query.join('&')}` : collection.slug,
        upload ? `with ${upload.file}${upload.name === upload.file ? '' : ` as "${upload.name}"`}` : '',
        mutation ? print(mutation) : data ? JSON.stringify(data) : '',
      ]
        .filter(Boolean)
        .join(' '),
    )
    .join('\n    ')

export const readCase = (lines: string[], collections: Collection[]): Case => {
  const steps = lines.map((line) => {
    const parts = line.trim().match(/^(update (?:global|many)|[\w-]+) ([\w-]+)(?:\?(\S+))?(?: with (\S+)(?: as "(.*?)")?)?(?: ((?:mutation )?[[{].*))?$/)
    if (!parts) {
      throw new Error(`Not a write as the report shows it: ${line}`)
    }
    const [, kind, slug, query, file, name = file, data] = parts
    return {
      slug,
      step: {
        kind: kind as Kind,
        query: query?.split('&') ?? [],
        ...(data?.startsWith('mutation') ? { mutation: [data] } : data ? { data: JSON.parse(data) } : {}),
        ...(file ? { upload: { file, name: name! } } : {}),
      },
    }
  })
  const [{ slug: wanted, step }] = steps as [(typeof steps)[0]]
  const collection = collections.find(
    ({ isGlobal, slug }) => slug === wanted && Boolean(isGlobal) === (step.kind === 'update global'),
  )
  if (!collection) {
    throw new Error(`No collection ${wanted} to write to`)
  }
  return { collection, steps: steps.map(({ step }) => step) }
}

const emptied = (fields: Field[] = []): Data =>
  Object.assign(
    {},
    ...fields.map(({ fields, name, tabs, type }) => {
      if (tabs) {
        return emptied(tabs)
      }
      if (!name) {
        return emptied(fields)
      }
      const isList = ['array', 'blocks'].includes(type)
      return { [name]: isList ? [] : fields ? emptied(fields) : null }
    }),
  )

export const complete = (data: any, empty: any): any =>
  [data, empty].every((value) => value && typeof value === 'object' && !Array.isArray(value))
    ? Object.fromEntries(Object.keys({ ...empty, ...data }).map((name) => [name, complete(data[name], empty[name])]))
    : data === undefined
      ? empty
      : data

const isWrite = (kind: string) => /^(create|delete|duplicate|restore|update)/.test(kind)

const isRefused = ({ body, status }: Answer) => status >= 400 || Boolean((body as any)?.errors?.length)

const envelope = ['', 'data', 'doc', 'docs', 'errors', 'refreshedToken', 'result', 'token', 'user', 'version']

export const normalize = (value: any, names: Map<unknown, string>, slug?: string, at: string[] = ['']): unknown => {
  if (Array.isArray(value)) {
    return value.map((item) => normalize(item, names, slug, at))
  }
  if (value && typeof value === 'object') {
    const from = at.at(-1) === 'user' ? value.collection : value.relationTo
    const isOther = slug && typeof from === 'string' && from !== slug
    return Object.fromEntries(
      Object.keys(value)
        .sort()
        .map((name) => [
          name,
          isOther && typeof value[name] === 'number' ? value[name] : normalize(value[name], names, slug, [...at, name]),
        ]),
    )
  }
  const key = at.at(-1)!
  const isOwn = ['id', 'parent'].includes(key) && at.slice(0, -1).every((name) => envelope.includes(name))
  const isJoined = key === 'docs' || (key === 'value' && at.at(-2) === 'docs')
  if (names.has(value) && (typeof value === 'string' || isOwn || isJoined)) {
    return names.get(value)
  }
  if (key === 'apiKeyLast4') {
    return [...names].find(([id]) => String(id).endsWith(value))?.[1] ?? value
  }
  if (key === 'exp' && value > 1e9) {
    return `in ${Math.round((value - Date.now() / 1000) / 60)} minutes`
  }
  if (typeof value !== 'string') {
    return value
  }
  if (/^eyJ[\w-]+\.eyJ[\w-]+\.[\w-]+$/.test(value)) {
    const claims = JSON.parse(Buffer.from(value.split('.')[1]!, 'base64url').toString())
    return normalize({ ...claims, exp: claims.exp - claims.iat, iat: 'now' }, names, slug, at)
  }
  if (/^\d{4}-\d\d-\d\dT(?!00:00:00.000Z)/.test(value) && Math.abs(Date.now() - Date.parse(value)) < 30 * 86_400_000) {
    return 'now'
  }
  if (/^[\dA-F]{24}$/.test(value) && names.has(value.toLowerCase())) {
    return `${names.get(value.toLowerCase())} in capitals`
  }
  if (/^([\da-f]{24}|[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12})$/.test(value)) {
    names.set(value, `new id ${names.size + 1}`)
    return names.get(value)
  }
  if (/^v1:[\da-f]{16}:[\da-f]{24}:[\da-f]{32}:/.test(value)) {
    return 'an encrypted token'
  }
  return value
    .replace(/(?<![\da-z])[pc](?=-[\da-z]{8}-\d+-)/g, 'file')
    .replace(/(?<=\/)\d+(?=\/)/, (id) => names.get(Number(id)) ?? id)
    .replace(/(?<![-\w])[\da-f]{24}(?!\w)/g, (id) => names.get(id) ?? 'random')
    .replace(/\d{4}-\d\d-\d\dT\d{6}\.\d{3}Z/, 'now')
    .replace(/(?<=\/file\/.*[?&]version=)[\w-]+/, 'a version')
    .replace(/[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}/g, 'random')
    .replace(/(?<=-)([\da-f]{32}|[\da-f]{24})(?![\da-z])/g, 'random')
    .replace(/(?<=(\/|%2F)doc-)[\da-z]{8}(?![\da-z])/g, 'random')
    .replace(/(?<=\bID |")[\da-f]{24}(?="|$)/g, 'random')
    .replace(/(?<=boundary=)[-\w]+/, 'random')
    .replace(/(?<=-no-ending)-\d+(?![\da-z])/, '-version')
    .replace(/(?<=\w)-\d{2,}(?=(-random(-\d+)?)?\.\w+(\?|$))/g, '-version')
}

type Names = Map<unknown, string>

export const sameNumbers = (a: any, b: any, names: [Names, Names]): unknown => {
  if (typeof a === 'number' && typeof b === 'number') {
    return names[0].has(a) && names[0].get(a) === names[1].get(b) ? a : b
  }
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') {
    return b
  }
  if (Array.isArray(b)) {
    return b.map((item, index) => sameNumbers(a[index], item, names))
  }
  return Object.fromEntries(Object.entries(b).map(([key, value]) => [key, sameNumbers(a[key], value, names)]))
}

export const hasBrokenTime = (text: string) =>
  [...text.matchAll(/\b(?:created|deleted|updated)At"?: ?("(?:[^"\\]|\\.)*"|[^\s,}]*)/g)].some(
    ([, value]) => value !== 'null' && !(value!.startsWith('"') && Date.parse(JSON.parse(value!)) > 0),
  )

type Asked = { answers: [Answer, Answer]; differences: string[]; step: string }

const withCases = <T>(
  { app, database, seed }: { app: string; database: string; seed: number },
  use: (both: {
    broken: Difference[]
    collections: Collection[]
    documents: number
    loggedIn: boolean
    next: (random: Random) => Case
    run: (tried: Case, isOnPurpose?: (difference: string) => boolean) => Promise<Asked[]>
    stuck: Set<string>
  }) => Promise<T>,
) =>
  withServers({ app, database, ownDatabases: true }, async ({ api, broken, call, collections, config, loggedIn, post, schema, send, stayLoggedIn }) => {
    const ids = new Map<string, unknown[]>()
    const real: Map<string, unknown>[] = [new Map(), new Map()]
    const withRichText = (random: Random): Random => ({ ...random, richText: () => richText(random, ids) })
    const globals = ((config.globals ?? []) as Collection[]).map((global) => ({ ...global, isGlobal: true }))
    const locales: string[] = (config.localization?.locales ?? []).map((locale: string | { code: string }) =>
      typeof locale === 'string' ? locale : locale.code,
    )
    const started = Date.now().toString(36)
    const keepsHalves = database === 'sqlite'
    let files = 0

    const resolve = (text: string, side: number) =>
      text.replace(/"document \d+ of [\w-]+"/g, (name) =>
        JSON.stringify(real[side]!.get(JSON.parse(name))),
      )
    const bodyOf = async (side: number, data?: Data, upload?: Upload): Promise<RequestInit> => {
      if (!upload) {
        return data ? { body: resolve(JSON.stringify(data), side), headers: { 'Content-Type': 'application/json' } } : {}
      }
      const form = new FormData()
      const file = Bun.file(path.join(payloadDir, 'test/uploads', upload.file))
      const name = upload.name.replace(/(?<=^|\/)(?=[^./])/, `${'pc'[side]}-${started}-${files}-`)
      form.set('_payload', resolve(JSON.stringify(data), side))
      form.set('file', new Blob([await file.bytes()], { type: file.type }), name)
      return { body: form }
    }
    const { formatNames, toWords } = await import(path.join(payloadDir, 'packages/payload/src/utilities/formatLabels.ts'))
    const mutate = (random: Random, kind: string, { graphQL, isGlobal, slug }: Collection) => {
      const own = isGlobal ? graphQL?.name : graphQL?.singularName
      const name = own ? toWords(own, true) : formatNames(slug).singular
      const verb = { restore: 'restoreVersion', 'update global': 'update' }[kind] ?? kind
      const id = kind === 'restore' ? '$version' : '$own'
      return schema && askMutation(random, schema, `${verb}${name}`, [...ids.values()].flat(), id)
    }
    const stuck = new Set<string>()
    const failed = new Set<string>()
    const remove = async (slug: string, ids: unknown[]) => {
      if (ids.every((id) => id === undefined)) {
        return
      }
      const [{ error, ok, result }] = await call('delete', (side) => ({
        ...(ids[side] ? { id: ids[side] } : { where: { id: { in: [] } } }),
        collection: slug,
        overrideAccess: true,
        trash: true,
      }))
      if (result?.errors?.length || (!ok && error.name !== 'NotFound')) {
        stuck.add(slug)
      }
    }

    const removeLeftovers = async (slug: string) => {
      const [one, other] = (
        await call('find', () => ({ collection: slug, depth: 0, limit: 0, overrideAccess: true, select: { id: true }, trash: true }))
      ).map(({ result }) => (result?.docs ?? []).map(({ id }: { id: unknown }) => id)) as [unknown[], unknown[]]
      for (const id of one.filter((id) => typeof id === 'number' && !other.includes(id))) {
        await remove(slug, [id, undefined])
      }
    }

    const base = withRichText(generator(seed))
    for (let round = 0; round < 5; round++) {
      for (const collection of collections) {
        const { slug, upload } = collection
        const data = dataFor(base, collection, ids, true)
        const create = async (side: number) => ({
          ...(await bodyOf(side, data, { file: 'small.png', name: `base-${round}.png` })),
          method: 'POST',
          path: `${api}/${slug}?depth=0`,
        })
        const [one, other] = upload
          ? (await send(create)).map(({ body }) => (body as any)?.doc?.id)
          : (
              await call('create', (side) => ({
                collection: slug,
                data: JSON.parse(resolve(JSON.stringify(data), side)),
                depth: 0,
                overrideAccess: true,
              }))
            ).map(({ ok, result }) => (ok ? result.id : undefined))
        if (one === undefined || other === undefined || (one !== other && typeof one === 'number')) {
          if (one ?? other) {
            await remove(slug, [one, other])
          }
          keepsHalves && (await removeLeftovers(slug))
          continue
        }
        const name = one === other ? one : `document ${real[0]!.size + 1} of ${slug}`
        ids.set(slug, [...(ids.get(slug) ?? []), name])
        if (one !== other) {
          real[0]!.set(name, one)
          real[1]!.set(name, other)
        }
      }
    }

    const run = async ({ collection, steps }: Case, isOnPurpose = (_: string) => false) => {
      files++
      await stayLoggedIn()
      const { fields, isGlobal, slug, trash, versions } = collection
      const names = real.map((side) => new Map([...side].map(([name, id]) => [id, name] as [unknown, string])))
      const own: unknown[] = [undefined, undefined]
      const made: unknown[][] = []
      const asked: Asked[] = []
      const everyLocale = locales.length ? '&locale=all' : ''

      const ask = (method: string, at: (id: unknown, side: number) => string, data?: Data, upload?: Upload) =>
        send(async (side) => ({
          ...(await bodyOf(side, data, upload)),
          method,
          path: `${api}/${isGlobal ? 'globals/' : ''}${slug}${at(own[side], side)}`,
        }))
      const tokens: (string | undefined)[] = []
      const askAccount = async (kind: AccountKind, parameters: string, data: Data = {}) => {
        const { token, ...account } = data
        const secrets: unknown[] = []
        if (kind === 'verify') {
          const users = await call('findByID', (side) => ({
            collection: slug,
            disableErrors: true,
            id: own[side],
            overrideAccess: true,
            showHiddenFields: true,
          }))
          secrets.push(...users.map(({ result }) => result?._verificationToken))
        }
        if (kind === 'reset-password') {
          const forgotten = await call('forgotPassword', () => ({ collection: slug, data: account, disableEmail: true }))
          secrets.push(...forgotten.map(({ result }) => token ?? result))
        }
        const answers = await send(async (side) => {
          const secret = secrets[side] ?? 'none'
          const isRead = kind === 'me' || kind === 'api-key'
          const body = kind === 'reset-password' ? { password: data.password, token: secret } : data
          const { headers, ...request } = await bodyOf(side, isRead ? undefined : body)
          const own = tokens[side] ? `JWT ${tokens[side]}` : ''
          const Authorization = kind === 'api-key' ? `${slug} API-Key ${data.apiKey}` : own
          return {
            ...request,
            headers: { ...headers, ...(kind === 'unlock' ? {} : { Authorization }) },
            method: isRead ? 'GET' : 'POST',
            path: `${api}/${slug}/${{ 'api-key': 'me', verify: `verify/${secret}` }[kind as string] ?? kind}${parameters}`,
          }
        })
        for (const [side, { body }] of answers.entries()) {
          tokens[side] = (body as any)?.refreshedToken ?? (body as any)?.token ?? tokens[side]
        }
        return answers
      }
      const askToMutate = async (mutation: string, restored: unknown[]) => {
        const answers = await send((side) => {
          const ids = { $own: own[side], $version: restored[side] }
          return post(resolve(mutation, side).replace(/\$(own|version)/g, (name) => JSON.stringify(ids[name as '$own'])))
        })
        return answers.map(({ body, status }) => {
          const { errors, ...rest } = withoutOrder(body)
          return { body: { ...rest, errors: errors?.map((error: object) => ({ ...error, locations: 'left out' })) }, status }
        }) as [Answer, Answer]
      }
      const one = (id: unknown) => (isGlobal ? '' : `/${id}`)
      const versionsOf = async (more: string) => {
        const answers = await ask(
          'GET',
          (id) => `/versions?depth=0${more}${isGlobal ? '' : `&where[parent][equals]=${id}`}`,
        )
        const found = answers.map(({ body }) => (body as { docs?: { id: unknown }[] })?.docs ?? [])
        const oldest = found.map((docs) => docs[0]?.id ?? 0)
        for (const version of found.flat()) {
          version.id = 'a version'
        }
        if (isGlobal) {
          for (const [side, answer] of answers.entries()) {
            answer.body = { docs: found[side] }
          }
        }
        return { answers, oldest }
      }
      const isSame = (step: string, answers: [Answer, Answer]) => {
        for (const [side, { body }] of answers.entries()) {
          const id = isGlobal && ((body as any)?.id ?? (body as any)?.result?.id)
          id && names[side]!.set(id, 'this global')
        }
        const [a, b] = answers.map(({ body, status }, side) => ({ body: normalize(body, names[side]!, slug), status }))
        b!.body = sameNumbers(a!.body, b!.body, names as [Names, Names])
        const differences = compareAnswers(a!, b!).map((difference) => `${step}: ${difference}`)
        asked.push({ answers, differences, step })
        return differences.every(isOnPurpose)
      }
      const remember = (answers: Answer[], name: string) => {
        const created = answers.map(({ body }) => ((body as any)?.data ?? (body as any))?.doc?.id)
        made.push(created)
        for (const [side, id] of created.entries()) {
          id === undefined || names[side]!.set(id, name)
        }
        return created
      }

      const again = `?depth=0&draft=true${trash ? '&trash=true' : ''}${everyLocale}`

      if (isGlobal) {
        const random = generator(1)
        const resetIn = async (query: string) => {
          const isReset = async (data: Data) => (await ask('POST', () => query, data)).every(({ status }) => status === 200)
          const empty = { ...emptied(fields), _status: 'draft' }
          let reset = await isReset(empty)
          for (let left = 10; left > 0 && !reset; left--) {
            reset = await isReset(complete(dataFor(random, collection, ids, true), empty))
          }
          return reset
        }
        const resets = []
        for (const query of locales.length ? locales.map((locale) => `?locale=${locale}`) : ['']) {
          resets.push(await resetIn(query))
        }
        if (!isSame('read before', await ask('GET', () => again))) {
          if (resets.includes(false) || failed.has(slug)) {
            stuck.add(slug)
          }
          return asked
        }
      }
      try {
        for (const { data, kind, mutation, query, upload } of steps) {
          const sort = isGlobal ? '-updatedAt' : 'updatedAt'
          const restored = kind === 'restore' ? (await versionsOf(`&limit=1&sort=${sort}`)).oldest : []
          const parameters = (...more: string[]) => ([...query, ...more].length ? `?${[...query, ...more].join('&')}` : '')
          const answers = mutation
            ? await askToMutate(print(mutation), restored)
            : isAccount(kind)
              ? await askAccount(kind, parameters(), data)
              : await {
                access: () => ask('POST', (id) => `/access${one(id)}`),
                create: () => ask('POST', () => parameters(), data, upload),
                delete: () => ask('DELETE', (id) => `/${id}${parameters()}`),
                duplicate: () => ask('POST', (id) => `/${id}/duplicate${parameters()}`),
                read: () => ask('GET', (id) => `${one(id)}${parameters()}`),
                restore: () => ask('POST', (_, side) => `/versions/${restored[side]}${parameters()}`),
                update: () => ask('PATCH', (id) => `/${id}${parameters()}`, data, upload),
                'update global': () => ask('POST', () => parameters(), data),
                'update many': () => ask('PATCH', (id) => parameters(`where[id][equals]=${id}`), data, upload),
                validate: () => ask('POST', (id) => `${one(id)}/validate${parameters()}`, data),
              }[kind]()
          if (kind === 'create') {
            ;[own[0], own[1]] = remember(answers, 'this document')
          } else if (kind === 'duplicate') {
            remember(answers, `copy ${made.length} of it`)
          }
          if (isGlobal && hasFailed(answers[0])) {
            failed.add(slug)
          }
          const isMissing = !isGlobal && own.includes(undefined)
          if (!isSame(kind, answers) || isMissing || answers[0].status === 0 || hasFailed(answers[0])) {
            return asked
          }
          const refused = answers.map(isRefused)
          if (refused[0] !== refused[1] || (refused[0] && keepsHalves && isWrite(kind))) {
            return asked
          }
          if (kind !== 'read' && !isSame(`read after ${kind}`, await ask('GET', (id) => `${one(id)}${again}`))) {
            return asked
          }
        }
        if (versions) {
          isSame('versions', (await versionsOf(`&limit=${isGlobal ? steps.length : 0}&sort=-updatedAt${everyLocale}`)).answers)
        }
        return asked
      } finally {
        for (const created of made) {
          await remove(slug, created)
        }
        if (keepsHalves && !isGlobal && asked.some(({ answers: [payload] }) => isRefused(payload))) {
          await removeLeftovers(slug)
        }
      }
    }

    try {
      return await use({
        broken,
        collections: [...collections, ...globals],
        documents: [...ids.values()].flat().length,
        loggedIn,
        next: (random) => {
          const usable = [...collections, ...globals].filter(({ slug }) => !stuck.has(slug))
          return caseFor(withRichText(random), usable, ids, locales, mutate)
        },
        run,
        stuck,
      })
    } finally {
      for (const { slug } of collections.filter(({ upload }) => upload)) {
        for (const id of ids.get(slug) ?? []) {
          await remove(slug, real.map((names) => names.get(id as string) ?? id))
        }
      }
    }
  })

export const writeToBoth = (app: string, database: string, seed: number, lines: string[]) =>
  withCases({ app, database, seed }, async ({ collections, run }) =>
    (await run(readCase(lines, collections), () => true)).map(({ answers: [payload, cargohold], differences, step }) => ({
      cargohold,
      differences,
      payload,
      step,
    })),
  )

export const compareRandomWrites = ({
  app,
  database,
  purposes,
  seconds,
  seed,
}: {
  app: string
  database: string
  purposes: Purpose[]
  seconds: number
  seed: number
}) =>
  withCases({ app, database, seed }, async ({ broken, collections, documents, loggedIn, next, run, stuck }) => {
    let accepted = 0
    let requests = 0
    const onPurpose = new Map<Purpose, number>()
    const lastOn = new Map<Collection, string>()

    const check = async (tried: Case) => {
      const text = show(tried)
      const used = new Set<Purpose>()
      const asked = await run(tried, (difference) => {
        const purpose = purposeOf(purposes, text, difference)
        purpose && used.add(purpose)
        return Boolean(purpose)
      })
      requests += asked.length
      const unexplained = asked.at(-1)!.differences.find((difference) => !purposeOf(purposes, text, difference))
      const isLeftover = unexplained?.startsWith('read before')
      isLeftover || lastOn.set(tried.collection, text)
      return {
        isAccepted: asked.some(
          ({ answers: [{ body, status }], step }) =>
            /^(create|update global)$/.test(step) && status < 300 && !(body as any)?.errors?.length,
        ),
        leftBy: isLeftover ? lastOn.get(tried.collection) : undefined,
        unexplained,
        used,
      }
    }

    const found = new Map<string, Difference>()
    const end = Date.now() + seconds * 1000
    let cases = 0
    while (Date.now() < end && !collections.every(({ slug }) => stuck.has(slug))) {
      let tried = next(generator(seed + ++cases))
      if (database === 'sqlite' && hasBrokenTime(show(tried))) {
        continue
      }
      const { isAccepted, leftBy, unexplained, used } = await check(tried)
      accepted += Number(isAccepted)
      for (const purpose of unexplained ? [] : used) {
        onPurpose.set(purpose, (onPurpose.get(purpose) ?? 0) + 1)
      }
      let text = unexplained && (await check(tried)).unexplained
      if (!text || stuck.has(tried.collection.slug)) {
        continue
      }
      for (let isSmaller = !leftBy, left = 200; isSmaller; ) {
        isSmaller = false
        for (const candidate of smaller(tried)) {
          if (left-- <= 0 || Date.now() > end + 30_000) {
            break
          }
          const still = (await check(candidate)).unexplained
          if (still) {
            tried = candidate
            text = still
            isSmaller = true
            break
          }
        }
      }
      const shape = [
        ...(leftBy ? [tried.collection.slug] : tried.steps).map((step) =>
          typeof step === 'string' ? step : [step.kind, ...step.query].join(' ').replace(/(?<=uploadEdits\S*)=[^&]*/g, ''),
        ),
        text.replace(/\d+/g, 'N').replace(/: Payload .*/, ''),
      ].join(' ')
      const known = found.get(shape)
      known ? known.count++ : found.set(shape, { asked: leftBy ?? show(tried), count: 1, difference: text })
    }
    return {
      accepted,
      cases,
      differences: [...broken, ...[...found.values()].sort((a, b) => b.count - a.count)],
      documents,
      loggedIn,
      onPurpose,
      requests,
      stuck: [...stuck],
    }
  })
