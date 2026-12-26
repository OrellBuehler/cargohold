import { type Random, odd, words } from './random.ts'

type TypeRef = { kind: string; name: null | string; ofType?: TypeRef }

type Input = { name: string; type: TypeRef }

export type SchemaType = {
  enumValues?: { name: string }[]
  fields?: ({ args: Input[] } & Input)[]
  inputFields?: Input[]
  kind: string
  name: string
  possibleTypes?: { name: string }[]
}

export type Part = Group | string

type Group = {
  brackets: '()' | '[]' | '{}'
  items: Part[][]
  needsOne?: boolean
  required?: number
  shapes?: Record<string, string>
}

export type Schema = Map<string, SchemaType>

const typeRef = 'kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name } } } }'

export const schemaQuery = `{ __schema { types {
  kind name enumValues { name } possibleTypes { name }
  fields { name args { name type { ${typeRef} } } type { ${typeRef} } }
  inputFields { name type { ${typeRef} } }
} } }`

const bare = ({ name, ofType }: TypeRef): string => (ofType ? bare(ofType) : name!)

const isMany = ({ kind, ofType }: TypeRef) => kind === 'LIST' || ofType?.kind === 'LIST'

const isLeaf = (schema: Schema, type: TypeRef) => ['ENUM', 'SCALAR'].includes(schema.get(bare(type))!.kind)

const some = <T>(random: Random, items: T[], most: number) => {
  const start = random.below(items.length)
  const step = 1 + random.below(items.length)
  const picked = Array.from({ length: 1 + random.below(most) }, (_, index) => items[(start + index * step) % items.length]!)
  return [...new Set(picked)]
}

const scalar = (random: Random, name: string, ids: unknown[]) => {
  switch (name) {
    case 'Boolean':
      return String(random.chance(0.5))
    case 'DateTime':
      return JSON.stringify(random.chance(0.8) ? new Date(Date.UTC(2000 + random.below(30), random.below(12))) : random.pick(odd))
    case 'EmailAddress':
      return `"user${random.below(20)}@example.com"`
    case 'Float':
    case 'Int':
      return String(random.chance(0.5) ? random.pick(ids.filter(Number.isInteger).concat(1)) : random.pick([-1, 0, 1, 2, 10, 1000]))
    default:
      return JSON.stringify(random.chance(0.4) ? String(random.pick(ids)) : random.pick(random.chance(0.8) ? words : odd))
  }
}

const valueOf = (random: Random, schema: Schema, wanted: TypeRef, ids: unknown[], depth = 0): Part => {
  const type = wanted.kind === 'NON_NULL' ? wanted.ofType! : wanted
  if (type === wanted && random.chance(0.03)) {
    return 'null'
  }
  if (type.kind === 'LIST') {
    const items = Array.from({ length: 1 + random.below(3) }, () => [valueOf(random, schema, type.ofType!, ids, depth)])
    return { brackets: '[]', items }
  }
  const { enumValues, inputFields, name } = schema.get(type.name!)!
  if (enumValues) {
    return random.pick(enumValues).name
  }
  if (!inputFields) {
    return scalar(random, name, ids)
  }
  const isNested = (field: Input) => ['AND', 'OR'].includes(field.name)
  const required = inputFields.filter(({ type }) => type.kind === 'NON_NULL')
  const others = inputFields.filter(
    (field) => !required.includes(field) && (!isNested(field) || (depth < 3 && random.chance(0.5))),
  )
  const most = name.startsWith('mutation') ? 12 : name.endsWith('_operator') ? 1 : 2
  const picked = [...required, ...(others.length ? some(random, others, most) : [])]
  return {
    brackets: '{}',
    items: picked.map((field) => [
      `${field.name}: `,
      field.type.name === 'String' && /^(created|deleted|updated)At$/.test(field.name)
        ? scalar(random, 'DateTime', ids)
        : valueOf(random, schema, field.type, ids, depth + 1),
    ]),
    required: required.length,
    shapes: name.endsWith('_operator')
      ? Object.fromEntries(inputFields.map((field) => [`${field.name}: `, `${name} ${bare(field.type)}`]))
      : undefined,
  }
}

const sorts = (random: Random, schema: Schema, type: TypeRef) => {
  const docs = schema.get(bare(type))?.fields?.find(({ name }) => name === 'docs')
  const fields = schema.get(docs ? bare(docs.type) : '')?.fields ?? []
  const names = ['id', ...fields.filter(({ type }) => !isMany(type) && isLeaf(schema, type)).map(({ name }) => name)]
  return JSON.stringify(`${random.pick(['', '-'])}${random.pick(names)},id`)
}

const fieldOf = (
  random: Random,
  schema: Schema,
  field: NonNullable<SchemaType['fields']>[number],
  ids: unknown[],
  depth: number,
  id?: string,
) => {
  const required = field.args.filter(({ type }) => type.kind === 'NON_NULL')
  const others = field.args.filter(({ type }) => type.kind !== 'NON_NULL' && random.chance(0.25))
  const items = [...required, ...others].map(({ name, type }) => [
    `${name}: `,
    id && name === 'id' ? id : name === 'sort' ? sorts(random, schema, field.type) : valueOf(random, schema, type, ids),
  ])
  return [field.name, { brackets: '()', items, required: required.length }, ...selectionOf(random, schema, bare(field.type), ids, depth + 1)] as Part[]
}

const selectionOf = (random: Random, schema: Schema, name: string, ids: unknown[], depth: number): Part[] => {
  const { fields, possibleTypes } = schema.get(name)!
  if (possibleTypes?.length) {
    const items = some(random, possibleTypes, 3).map((type) => [
      `... on ${type.name}`,
      ...selectionOf(random, schema, type.name, ids, depth),
    ])
    return [{ brackets: '{}', items: [['__typename'], ...items], needsOne: true }]
  }
  if (!fields) {
    return []
  }
  const allowed = depth < 5 ? fields : fields.filter(({ type }) => isLeaf(schema, type))
  const docs = random.chance(0.8) ? fields.filter((field) => field.name === 'docs') : []
  const picked = allowed.length ? [...new Set([...docs, ...some(random, allowed, 4)])] : []
  const items = picked.map((field) => fieldOf(random, schema, field, ids, depth))
  return [{ brackets: '{}', items: items.length ? items : [['__typename']], needsOne: true }]
}

export const askGraphQL = (random: Random, schema: Schema, ids: unknown[]): Part[] => {
  const queries = schema.get('Query')!.fields!.filter(({ name }) => !/^(docAccess|Access$)/.test(name))
  return [{ brackets: '{}', items: [fieldOf(random, schema, random.pick(queries), ids, 0)], needsOne: true }]
}

export const askMutation = (random: Random, schema: Schema, name: string, ids: unknown[], id: string): Part[] | undefined => {
  const field = schema.get('Mutation')?.fields?.find((one) => one.name === name)
  if (!field) {
    return
  }
  const [, args, selection] = fieldOf(random, schema, field, ids, 0, id) as [string, Group, Group?]
  const hasID = selection && schema.get(bare(field.type))!.fields?.some((one) => one.name === 'id')
  const items = selection?.items.filter(([first]) => first !== 'id') ?? []
  const wanted: Group[] = selection
    ? [{ ...selection, items: hasID ? [['id'], ...items] : items, required: hasID ? 1 : 0 }]
    : []
  return ['mutation', { brackets: '{}', items: [[`doc: ${name}`, args, ...wanted]], needsOne: true }]
}

export const print = (parts: Part[]): string =>
  parts
    .map((part) => {
      if (typeof part === 'string') {
        return part
      }
      const inner = part.items.map(print).join(part.brackets === '{}' && part.needsOne ? ' ' : ', ')
      if (part.brackets === '()') {
        return inner && `(${inner})`
      }
      return part.needsOne ? ` { ${inner} }` : `${part.brackets[0]}${inner}${part.brackets[1]}`
    })
    .join('')
    .trim()

export const shapesOf = (parts: Part[]): string[] =>
  parts.flatMap((part) =>
    typeof part === 'string'
      ? []
      : part.items.flatMap((item) => [
          ...(part.shapes ? [`${part.shapes[item[0] as string]} ${print(item)}`] : []),
          ...shapesOf(item),
        ]),
  )

const byText = (a: string, b: string) => Number(a > b) - Number(a < b)

const comparable = (item: unknown) =>
  JSON.stringify(item).replace(/[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}/g, 'random')

export const withoutOrder = (value: any): any => {
  if (Array.isArray(value)) {
    return value.map(withoutOrder)
  }
  if (!value || typeof value !== 'object') {
    return value
  }
  return Object.fromEntries(
    Object.entries(value).toSorted(([a], [b]) => (a < b ? -1 : 1)).map(([key, inner]) => {
      const items = withoutOrder(inner)
      const isSorted = key === 'docs' || !Array.isArray(items)
      return [key, isSorted ? items : items.toSorted((a, b) => byText(comparable(a), comparable(b)))]
    }),
  )
}

export const smaller = function* (parts: Part[]): Generator<Part[]> {
  for (const [index, part] of parts.entries()) {
    if (typeof part === 'string') {
      continue
    }
    const { items, needsOne, required = 0 } = part
    for (let at = items.length - 1; at >= required && (!needsOne || items.length > 1); at--) {
      yield parts.with(index, { ...part, items: items.toSpliced(at, 1) })
    }
    for (const [at, item] of items.entries()) {
      for (const next of smaller(item)) {
        yield parts.with(index, { ...part, items: items.with(at, next) })
      }
    }
  }
}
