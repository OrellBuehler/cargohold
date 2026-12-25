import { readFile } from 'node:fs/promises'
import path from 'node:path'

const checkout = process.env.PAYLOAD_CHECKOUT ?? path.resolve(import.meta.dirname, '../../../../compat/.payload')
const packages = path.join(checkout, 'packages')
const library = (name: string) => import(Bun.resolveSync(name, path.join(packages, 'graphql/src')))
const GraphQL: typeof import('graphql') = await library('graphql')
const { DateTimeResolver, EmailAddressResolver } = await library('graphql-scalars')
const { buildConfig } = await import(path.join(packages, 'payload/src/index.ts'))
const { configToSchema } = await import(path.join(packages, 'graphql/src/index.ts'))
const { GraphQLJSON, GraphQLJSONObject } = await import(path.join(packages, 'graphql/src/packages/graphql-type-json/index.ts'))

const { GraphQLBoolean, GraphQLEnumType, GraphQLFloat, GraphQLID, GraphQLInputObjectType, GraphQLInt, GraphQLList, GraphQLNonNull, GraphQLObjectType, GraphQLString, GraphQLUnionType } = GraphQL
const list = (type: any) => new GraphQLList(type)
const required = (type: any) => new GraphQLNonNull(type)
const Color = new GraphQLEnumType({ name: 'Color', values: { RED: {}, GREEN: { deprecationReason: 'Use RED' }, BLUE: {} } })
const Shape: any = new GraphQLInputObjectType({
  name: 'Shape',
  fields: () => ({
    x: { type: required(GraphQLFloat) },
    y: { type: GraphQLFloat, defaultValue: 1.5 },
    tags: { type: list(required(GraphQLString)) },
    color: { type: Color, defaultValue: 'RED' },
    inner: { type: Shape },
  }),
})
const Dog = new GraphQLObjectType({ name: 'Dog', fields: { name: { type: required(GraphQLString) }, barks: { type: GraphQLBoolean } } })
const Cat: any = new GraphQLObjectType({ name: 'Cat', fields: () => ({ name: { type: GraphQLString }, lives: { type: GraphQLInt }, friends: { type: list(Pet) } }) })
const Pet = new GraphQLUnionType({ name: 'Pet', types: [Dog, Cat] })
const Everything: any = new GraphQLObjectType({
  name: 'Everything',
  description: 'Every kind of value',
  fields: () => ({
    string: { type: GraphQLString },
    int: { type: GraphQLInt },
    float: { type: GraphQLFloat },
    boolean: { type: GraphQLBoolean },
    id: { type: GraphQLID },
    date: { type: DateTimeResolver },
    mail: { type: EmailAddressResolver },
    json: { type: GraphQLJSON },
    object: { type: GraphQLJSONObject },
    color: { type: Color },
    pet: { type: Pet },
    pets: { type: list(required(Pet)) },
    required: { type: required(GraphQLString) },
    list: { type: list(GraphQLInt) },
    strict: { type: list(required(GraphQLInt)) },
    matrix: { type: list(list(required(GraphQLInt))) },
    nested: { type: Everything },
    needed: { type: required(Everything) },
    old: { type: GraphQLString, deprecationReason: 'Gone' },
  }),
})
const echoed = {
  int: GraphQLInt,
  float: GraphQLFloat,
  string: GraphQLString,
  boolean: GraphQLBoolean,
  id: GraphQLID,
  ids: list(GraphQLID),
  date: DateTimeResolver,
  mail: EmailAddressResolver,
  json: GraphQLJSON,
  object: GraphQLJSONObject,
  color: Color,
  colors: list(required(Color)),
  shape: Shape,
  shapes: list(Shape),
  matrix: list(list(GraphQLInt)),
}
const types = (args: Record<string, any>) => Object.fromEntries(Object.entries(args).map(([name, type]) => [name, { type }]))

const data = JSON.parse(await readFile(path.join(import.meta.dirname, 'config.json'), 'utf8'))
const config = await buildConfig({
  ...data,
  db: { ...data.db, init: () => ({}) },
  graphQL: {
    queries: () => ({
      echo: { type: GraphQLJSON, args: types(echoed), resolve: async (_: unknown, args: unknown) => ({ ...(args as object) }) },
      must: { type: GraphQLJSON, args: types({ int: required(GraphQLInt), shape: required(Shape), ints: list(required(GraphQLInt)) }), resolve: async (_: unknown, args: unknown) => ({ ...(args as object) }) },
      everything: { type: Everything, args: types({ data: GraphQLJSON }), resolve: async (_: unknown, args: any) => args.data },
      needed: { type: required(Everything), args: types({ data: GraphQLJSON }), resolve: async (_: unknown, args: any) => args.data },
    }),
    mutations: () => ({
      change: { type: Everything, args: types({ data: GraphQLJSON }), resolve: async (_: unknown, args: any) => args.data },
    }),
  },
})
const { schema, validationRules } = configToSchema(config)

type Case = { query: string; variables?: Record<string, unknown>; operation?: string }

const own = new Set(['__schema', '__type', '__typename', 'echo', 'must', 'everything', 'needed', 'change'])

const run = async ({ operation, query, variables }: Case) => {
  const printed = (errors: readonly any[]) => ({ errors: errors.map((error) => error.toJSON()) })
  let document
  try {
    document = GraphQL.parse(query)
  } catch (error) {
    return printed([error])
  }
  const args = { contextValue: { req: {} }, document, operationName: operation, schema, variableValues: variables }
  let errors
  try {
    errors = GraphQL.validate(schema, document, [...GraphQL.specifiedRules, ...validationRules(args as never)])
  } catch (error) {
    return { crash: String(error) }
  }
  const definitions = document.definitions.filter((node) => !GraphQL.isExecutableDefinitionNode(node))
  errors = errors
    .filter(({ message }) => !/^Argument "\w+" has invalid value \$\w+\.$/.test(message))
    .filter(({ nodes: [node] = [] }: any) => !definitions.some((own) => own !== node && own.loc!.start <= node.loc.start && node.loc.end <= own.loc!.end))
  if (errors.some((error) => !(error instanceof GraphQL.GraphQLError))) {
    return { crash: 'error of another kind' }
  }
  if (errors.some(({ message }) => /^Cannot spread fragment .* within itself/.test(message))) {
    errors = errors.filter(({ message }) => !message.startsWith('Fields "'))
  }
  if (errors.length) {
    return printed(errors)
  }
  const node = GraphQL.getOperationAST(document, operation)
  if (!node || node.operation === 'subscription') {
    return { operation: node?.operation ?? null }
  }
  if (node.selectionSet.selections.some((field) => field.kind === 'Field' && !own.has(field.name.value))) {
    return { operation: node.operation }
  }
  const result: any = await GraphQL.execute(args)
  return { ...(result.errors ? printed(result.errors) : {}), data: result.data }
}

const syntax = [
  '', ' ', '#', '{', '}', '{}', '{ }', '{ a', '{ a }}', 'a', '...', '{ ...', '{ ...on }', '{ ... on Dog }', '{ ...on Dog { a }', '{ a: }', '{ :a }', '{ a(b) }', '{ a(b:) }', '{ a(b:1', '{ a() }', '{ a(b:$) }', '{ a @ }', '{ a @b( }', '{ a { } }',
  'query', 'query {', 'query A', 'query A(', 'query A() { a }', 'query A($a) { a }', 'query A($a:) { a }', 'query A($a:Int=) { a }', 'query A($a:Int=$b) { a }', 'query A($a:[Int) { a }', 'query A($a:Int!!) { a }', 'query A($a: Int = {a: $b}) { a }', 'query A(a: Int) { a }', 'query A { a } b',
  'mutation', 'subscription {', 'fragment', 'fragment on on Dog { a }', 'fragment a { b }', 'fragment a on { b }', 'fragment a on Dog', 'notanoperation Foo { field }', 'extend', 'extend a', 'type', 'type A', 'type A {', 'type A { a }', 'type A { a: }', 'type A { a: B }', 'type A implements B { a: C }', 'type A implements & B & C { a: D }', 'enum A { true }', 'enum A { a b }', 'enum A {', 'union A = ', 'union A = B | C', 'union A = | B', 'input A { a: B = 1 }', 'input A { a: B = $c }', 'scalar A', 'scalar A @b', 'interface A { a: B }', 'schema { query: A }', 'schema { a: A }', 'schema {', 'directive @a on FIELD', 'directive @a on NOWHERE', 'directive @a(b: C) repeatable on FIELD | QUERY', 'directive a', '"description" type A { a: B }', '"description" { a }', '"description" query { a }', '"""block""" extend type A { a: B }', 'extend type A', 'extend type A { b: C }', 'extend scalar A', 'extend schema { query: A }',
  '{ a(b: "', '{ a(b: "c', '{ a(b: "c\n") }', '{ a(b: "\\x") }', '{ a(b: "\\u12") }', '{ a(b: "\\u{110000}") }', '{ a(b: "\\u{}") }', '{ a(b: "\\uD83D") }', '{ a(b: "\\uD83D\\uDE00") }', '{ a(b: "\\u{1F600}") }', '{ a(b: """', '{ a(b: """c""") }', '{ a(b: """c\\"""d""") }', "{ a(b: 'c') }", '{ a(b: "\u0007") }',
  '{ a(b: 0) }', '{ a(b: 00) }', '{ a(b: 01) }', '{ a(b: -) }', '{ a(b: -1) }', '{ a(b: +1) }', '{ a(b: 1.) }', '{ a(b: .1) }', '{ a(b: 1.e1) }', '{ a(b: 1e) }', '{ a(b: 1e+) }', '{ a(b: 1.0e+5) }', '{ a(b: 1x) }', '{ a(b: 1_000) }', '{ a(b: 0x1) }', '{ a(b: 1.2.3) }', '{ a(b: 1a) }',
  '{ a..b }', '{ a.b }', '{ a & b }', '{ a | b }', '{ a = b }', '{ a ! }', '{ a [ }', '{ a(b: [1, 2) }', '{ a(b: {c: 1) }', '{ a(b: {c}) }', '{ a(b: {1: c}) }', '{ a ? b }', '{ a - b }', '{ ä }', '{ a \u00a0 }', '\ufeff{ a }', '{ a \u200b }', '{ 😀 }', '{ a(b: "😀") c ä }', '{ a \u0000 }',
  '# comment\n{ a', '{\n  a\n  b(\n}', '{\r\n a\r\n ? }', '{\r a\r ? }', '{ a # comment\n ? }', '{,,,a,,,b,,,', '{ on }', '{ ... on }', '{ true }', '{ null: a }', '{ fragment }', '{ a(on: true) }', '{ a(b: null, c: true, d: E, f: [], g: {}) }', '{ a @include(if: true) @skip(if: false) }', '{ a(b: "a" "b") }',
]

const p = (inside: string) => `{ Posts { docs { ${inside} } } }`
const valid = [
  '{ __typename }',
  '{ a: __typename b: __typename }',
  'query A { __typename } query B { b: __typename }',
  'query A { __typename } query A { b: __typename }',
  '{ __typename } query B { b: __typename }',
  '{ __typename } { b: __typename }',
  'mutation { __typename }',
  'subscription { __typename }',
  'subscription A { a } query B { __typename }',
  'query A($a: Int) { echo(int: $a) }',
  'query A($a: Int = 5, $b: [ID] = [1, "2"], $c: Shape = { x: 1 }) { echo(int: $a, ids: $b, shape: $c) }',
  'query A($a: Boolean!) { __typename @include(if: $a) b: __typename @skip(if: $a) }',
  'query A($a: Boolean = null) { __typename @include(if: $a) }',
  'query A($a: Boolean = true) { __typename @include(if: $a) }',
]
const rules = [
  '{ missing }', '{ Post }', '{ post }', '{ Posts }', '{ Posts { missing } }', p('titel'), p('title { a }'), p('meta'), p('meta { nope }'), p('author { nam }'), p('layout { text }'), p('layout { ... on Quot { text } }'), p('layout { ... on Quote { text sise } }'), p('layout { ... on Post { title } }'), p('layout { __typename }'), p('layout { }'), p('... on Person { name }'), p('... on Post { title }'), p('... on String { a }'), p('... on Post_Tag { a }'), p('... { title }'), p('... on mutationPostInput { title }'), p('source { value { name } }'), p('source { value { ... on Person { name } } relationTo }'), p('id title content'), p('tag tag'), p('_status'), p('rows { label id } '),
  p('title: count'), p('title title: count'), p('a: title a: count'), p('a: meta { note } a: meta { b: note }'), p('a: meta { b: note } a: meta { b: __typename }'), p('author(locale: en) { name } author(locale: de) { name }'), p('layout { ... on Quote { text } ... on Image { text } }'), p('layout { ... on Quote { a: text } ... on Image { a: alt } }'), p('layout { ... on Quote { a: size } ... on Image { a: alt } }'), p('layout { ... on Quote { a: text } ... on Quote { a: size } }'), p('...A') + ' fragment A on Post { a: title ...B } fragment B on Post { a: count }', p('...A ...B') + ' fragment A on Post { a: title } fragment B on Post { a: count }', p('...A a: count') + ' fragment A on Post { a: title }',
  '{ a: Posts(limit: 1) { totalDocs } a: Posts(limit: 2) { totalDocs } }', '{ a: Posts(limit: 1) { totalDocs } a: Posts(limit: 1) { page } }', '{ a: Posts(limit: 1, page: 2) { totalDocs } a: Posts(page: 2, limit: 1) { page } }', '{ a: echo(shape: {x: 1, y: 2}) a: echo(shape: {y: 2, x: 1}) }', '{ a: echo(int: 1) a: echo }', '{ a: echo a: must(int: 1, shape: {x: 1}) }',
  '{ echo(int: 1, int: 2) }', '{ echo(nope: 1) }', '{ echo(strin: "a") }', '{ Posts(limt: 1) { page } }', '{ must }', '{ must(int: 1) }', '{ must(int: null, shape: null) }', '{ must(int: 1, shape: {}) }', '{ must(int: 1, shape: {x: 1, z: 2}) }', '{ must(int: 1, shape: {x: 1, x: 2}) }', '{ must(int: 1, shape: {x: "1"}) }', '{ must(int: 1, shape: [{x: 1}]) }', '{ must(int: 1, shape: {x: 1, colr: RED}) }', '{ must(int: 1, shape: {x: 1, inner: {y: 1}}) }', '{ must(int: 1, shape: {x: 1}, ints: [1, null]) }', '{ must(int: 1, shape: {x: 1}, ints: 3) }',
  '{ echo(int: "1") }', '{ echo(int: 1.5) }', '{ echo(int: 2147483648) }', '{ echo(int: -2147483648) }', '{ echo(int: true) }', '{ echo(int: RED) }', '{ echo(int: [1]) }', '{ echo(int: {}) }', '{ echo(int: 1e3) }', '{ echo(float: 1) }', '{ echo(float: 1e3) }', '{ echo(float: 1.10) }', '{ echo(float: "1") }', '{ echo(float: 1e999) }', '{ echo(string: 1) }', '{ echo(string: a) }', '{ echo(string: """\n    a\n      b\n  """) }', '{ echo(boolean: 1) }', '{ echo(boolean: "true") }', '{ echo(id: 1) }', '{ echo(id: "a") }', '{ echo(id: 1.5) }', '{ echo(id: true) }', '{ echo(ids: [1, "a", null]) }', '{ echo(ids: 1) }', '{ echo(ids: [[1]]) }',
  '{ echo(color: RED) }', '{ echo(color: GREEN) }', '{ echo(color: REED) }', '{ echo(color: "RED") }', '{ echo(color: 1) }', '{ echo(colors: [RED, BLUE]) }', '{ echo(colors: [RED, null]) }', '{ echo(colors: RED) }', '{ echo(color: red) }',
  '{ echo(date: "2020-01-01") }', '{ echo(date: "2020-01-01T00:00:00Z") }', '{ echo(date: "2020-01-01T00:00:00.123+02:00") }', '{ echo(date: "2020-02-30T00:00:00Z") }', '{ echo(date: "2020-01-01T25:00:00Z") }', '{ echo(date: 1577836800000) }', '{ echo(date: "a") }', '{ echo(date: true) }', '{ echo(date: "2020-01-01T00:00:00z") }', '{ echo(date: "2020-01-01 00:00:00Z") }',
  '{ echo(mail: "a@b.ch") }', '{ echo(mail: "a") }', '{ echo(mail: 1) }', '{ echo(json: {a: [1, 2.5, "c", true, null, RED], b: {c: 1}}) }', '{ echo(json: 1) }', '{ echo(json: null) }', '{ echo(object: {a: 1}) }', '{ echo(object: 1) }', '{ echo(object: [1]) }', '{ echo(object: "a") }', '{ echo(matrix: [[1, 2], [null], null, 3]) }', '{ echo(matrix: 1) }', '{ echo(matrix: [1, 2]) }', '{ echo(shape: {x: 1, tags: "a", inner: {x: 2, tags: ["b", "c"], color: BLUE}}) }', '{ echo(shape: {x: 1, y: null, color: null}) }', '{ echo(shapes: [{x: 1}, null]) }', '{ echo(int: null, string: null, shape: null) }', '{ echo(json: {}) }', '{ echo(json: []) }', '{ echo(json: 12345678901234567890) }', '{ echo(json: 1.0) }',
  '{ __typename @nope }', '{ __typename @includ(if: true) }', '{ __typename @include }', '{ __typename @include(if: 1) }', '{ __typename @include(if: true, unless: false) }', '{ __typename @include(if: true) @include(if: true) }', '{ __typename @deprecated }', 'query @include(if: true) { __typename }', 'query A($a: Int @include(if: true)) { echo(int: $a) }', '{ ... @include(if: false) { __typename } a: __typename }', '{ ...A @skip(if: true) a: __typename } fragment A on Query { __typename }', 'fragment A on Query @include(if: true) { __typename } { ...A }', '{ __typename @specifiedBy(url: "a") }',
  '{ ...A }', '{ ...A } fragment A on Query { __typename }', '{ __typename } fragment A on Query { __typename }', '{ ...A } fragment A on Query { __typename } fragment A on Query { __typename }', '{ ...A } fragment A on Query { ...A }', '{ ...A } fragment A on Query { ...B } fragment B on Query { ...A }', '{ ...A } fragment A on Query { ...B ...B } fragment B on Query { ...C } fragment C on Query { ...A ...B }', '{ ...A } fragment A on Nope { __typename }', '{ ...A } fragment A on Post { title }', '{ ...A } fragment A on String { title }', '{ ...A } fragment A on Shape { x }', '{ ...a } fragment A on Query { __typename }', p('author { ...A }') + ' fragment A on Post { title }',
  '{ echo(int: $a) }', 'query A { echo(int: $a) }', 'query A($a: Int) { __typename }', 'query A($a: Int, $a: Int) { echo(int: $a) }', 'query A($a: String) { echo(int: $a) }', 'query A($a: Int) { must(int: $a, shape: {x: 1}) }', 'query A($a: Int = 1) { must(int: $a, shape: {x: 1}) }', 'query A($a: Int!) { must(int: $a, shape: {x: 1}) }', 'query A($a: Nope) { echo(int: $a) }', 'query A($a: Post) { echo(json: $a) }', 'query A($a: Inte) { echo(int: $a) }', 'query A($a: Int = "a") { echo(int: $a) }', 'query A($a: Int! = 1) { echo(int: $a) }', 'query A($a: [Int]) { must(int: 1, shape: {x: 1}, ints: $a) }', 'query A($a: [Int!]) { must(int: 1, shape: {x: 1}, ints: $a) }', 'query A($a: Int) { must(int: 1, shape: {x: 1}, ints: [$a]) }', 'query A($a: Float) { echo(shape: {x: $a}) }', 'query A($a: Float!) { echo(shape: {x: $a, y: $a}) }', 'query A($a: Float) { echo(shape: {x: 1, y: $a}) }', 'query A($a: Int) { ...F } fragment F on Query { echo(string: $a) }', 'query A($a: Int) { ...F } query B { ...F } fragment F on Query { echo(int: $a) }', 'query A { ...F } fragment F on Query { echo(int: $a) }', 'query ($a: Int) { echo(string: $a) }', 'query ($a: Int) { __typename }', 'query A($a: Int = $b) { echo(int: $a) }', 'query A($a: Color = PINK) { echo(color: $a) }', 'query A($a: Shape = {y: 1}) { echo(shape: $a) }', 'query A($a: JSON) { echo(json: {a: $a, b: [$a]}, object: {c: $a}) }', 'query A($a: Int) { echo(json: $a) }', 'query A($a: Boolean) { __typename @include(if: $a) }',
  'type A { a: Int } { __typename }', '{ __typename } extend type Post { b: Int }', 'schema { query: Query } { __typename }', 'scalar A', 'directive @a on FIELD { __typename }', '{ __typename } input A { a: Int }',
  '{ Menu(locale: en) { label } }', '{ Menu(locale: fr) { label } }', '{ Menu(fallbackLocale: none) { label } }', '{ Posts(where: {title: {equals: 1}}) { page } }', '{ Posts(where: {titel: {equals: "a"}}) { page } }', '{ Posts(where: {title: {equal: "a"}}) { page } }', '{ Posts(where: {tag: {in: [red, dark_blue]}}) { page } }', '{ Posts(where: {tag: {in: [red, darkblue]}}) { page } }', '{ Posts(where: {AND: [{title: {equals: "a"}}, {OR: {count: {equals: "b"}}}]}) { page } }', '{ Post(id: "a") { id } }', '{ Post { id } }', 'mutation { createPost(data: {}) { id } }', 'mutation { createPost(data: {titl: "a"}) { id } }', 'mutation { createPost(data: {title: "a", rows: [{}]}) { id } }', 'mutation { createPost(data: {title: "a", source: {relationTo: people, value: 1}}) { id } }', 'mutation { createPost(data: {title: "a", source: {relationTo: peple, value: 1}}) { id } }', 'mutation { Posts { page } }', '{ createPost(data: {title: "a"}) { id } }', 'mutation { createPost(data: {title: 1, count: "a", published: 1, tag: [green]}) { id nope } }',
]
const shapes = [{ x: 1 }, { x: '1' }, {}, { x: 1, z: 1 }, { x: 1, colour: 'RED' }, { x: 1, color: 'PINK' }, { x: 1, inner: { x: null } }, { x: 1, inner: { inner: {} } }, { x: 1, tags: 'a' }, { x: 1, tags: ['a', null, 1] }, null, 1, 'a', [], [{ x: 1 }]]
const inputs: [string, unknown[]][] = [
  ['Int', [1, 1.5, '1', true, null, [], {}, 2147483648, -1, 1e3]],
  ['Int!', [1, null, 'a']],
  ['Float', [1, 1.5, '1', false, null]],
  ['String', ['a', 1, true, null, ['a'], { a: 1 }]],
  ['Boolean', [true, 'true', 0, null]],
  ['ID', ['a', 1, 1.5, true, null, [1]]],
  ['[Int]', [[1, null, 2], 1, ['a', 1, 'b'], null, [[1]]]],
  ['[Int!]!', [[1, null], [1], null, 'a']],
  ['[[Int]]', [[[1], null, 2], 1, [['a']]]],
  ['Color', ['RED', 'PINK', 'red', 1, null, ['RED'], { RED: 1 }]],
  ['DateTime', ['2020-01-01T00:00:00Z', '2020-01-01', 1577836800000, 'a', true, {}, null, '2020-01-01T00:00:00.5+01:00']],
  ['EmailAddress', ['a@b.ch', 'a', 1, null]],
  ['JSON', [{ a: [1, null, 'b'] }, 1, 'a', null, []]],
  ['JSONObject', [{ a: 1 }, [1], 'a', null, 1]],
  ['Shape', shapes],
  ['[Shape!]', [shapes, { x: 1 }]],
]
const given: Case[] = inputs.flatMap(([type, values]) => {
  const query = `query A($a: ${type}) { echo(json: $a) }`
  return [{ query }, ...values.map((value) => ({ query, variables: { a: value, b: 1 } }))]
})
given.push(
  { query: 'query A($a: Int, $b: String!) { echo(int: $a, string: $b) }', variables: { a: 'x' } },
  { query: 'query A($a: [Int]) { echo(json: $a) }', variables: { a: Array.from({ length: 120 }, () => 'a') } },
  { query: 'query A($a: Int = 3) { echo(int: $a) }', variables: { a: null } },
  { query: 'query A($a: Int = 3) { must(int: $a, shape: {x: 1}) }', variables: { a: null } },
  { query: 'query A($a: Int = 3) { must(int: $a, shape: {x: 1}) }' },
  { query: 'query A($a: Boolean = true) { __typename @include(if: $a) }', variables: { a: null } },
  { query: 'query A($a: Boolean!) { __typename @include(if: $a) b: __typename @skip(if: $a) }', variables: { a: true } },
  { query: 'query A($a: Boolean!) { __typename @include(if: $a) b: __typename @skip(if: $a) }', variables: { a: false } },
  { query: 'query A($a: Int) { echo(json: {a: $a, b: [$a]}, object: {c: $a}) }', variables: { a: 1 } },
  { query: 'query A($a: Int) { echo(matrix: [[$a], null], ids: [1, $a], shape: {x: 1, y: $a}) }' },
  { query: 'query A($a: Float) { echo(shape: {x: 1, y: $a}, shapes: [{x: 1, y: $a}]) }' },
  { query: 'query A($a: Float) { echo(shape: {x: 1, y: $a}) }', variables: { a: 2 } },
  { query: 'query A { __typename } query B { b: __typename }', operation: 'B' },
  { query: 'query A { __typename } query B { b: __typename }', operation: 'C' },
  { query: 'query A { __typename } query B { b: __typename }' },
  { query: 'query A { __typename } query B($a: Int!) { echo(int: $a) }', operation: 'A' },
  { query: 'query A($b: Int!) { echo(int: $b) } query B($a: Int!) { echo(int: $a) }', operation: 'A', variables: { b: 1 } },
)
const values: unknown[] = [
  null, {}, 1, 'a', [], { required: 'a' }, { required: null }, { required: 'a', needed: { required: 'b' } }, { required: 'a', needed: { required: null } }, { nested: { nested: { required: null } }, required: 'a' }, { nested: { required: 'a', nested: null }, required: 'b' },
  { list: [1, null, 'a', 2.5, 3], strict: [1, null, 2], matrix: [[1], [null], null, [2, 'b']], required: 'a' }, { list: 1, required: 'a' }, { list: 'abc', strict: { a: 1 }, required: 'a' }, { list: ['1', true, false, '', ' 2 '], required: 'a' },
  { string: 1, int: '1', float: '1.5', boolean: 1, id: 1, required: true }, { string: true, int: true, float: false, boolean: 0, id: 1.5, required: 1.5 }, { string: {}, int: {}, float: [], boolean: {}, id: {}, required: [] }, { string: ['a'], int: '', float: '', boolean: '', id: true, required: {} }, { int: 1.5, float: 'a', boolean: 'a', required: 'a' }, { int: 2147483648, float: 1e300, required: 'a' }, { int: '0x10', float: ' 5 ', required: '' }, { string: 1e21, id: 123456789, required: 0.1 },
  { date: '2020-01-01T00:00:00.000Z', required: 'a' }, { date: '2020-01-01', required: 'a' }, { date: 'a', required: 'a' }, { date: 1577836800000, required: 'a' }, { date: true, required: 'a' }, { date: '2020-01-01T10:00:00+02:00', required: 'a' }, { mail: 'a@b.ch', required: 'a' }, { mail: 'a', required: 'a' }, { mail: 1, required: 'a' }, { json: { a: [1] }, object: { b: 2 }, required: 'a' }, { json: 'a', object: 'a', required: 'a' }, { json: [], object: [1], required: 'a' }, { json: false, object: 1, required: 'a' },
  { color: 'RED', required: 'a' }, { color: 'PINK', required: 'a' }, { color: 1, required: 'a' }, { color: { a: 1 }, required: 'a' },
  { pet: { __typename: 'Dog', name: 'a' }, required: 'a' }, { pet: { __typename: 'Dog' }, required: 'a' }, { pet: { __typename: 'Cat', friends: [{ __typename: 'Dog' }, { __typename: 'Dog', name: 'b' }, null] }, required: 'a' }, { pet: { name: 'a' }, required: 'a' }, { pet: { __typename: 'Post' }, required: 'a' }, { pet: { __typename: 'Nope' }, required: 'a' }, { pet: { __typename: 'String' }, required: 'a' }, { pet: 'Dog', required: 'a' }, { pets: [{ __typename: 'Cat', lives: 9 }, { __typename: 'Dog' }], required: 'a' }, { pets: [null], required: 'a' }, { old: 'a', required: 'a' },
]
const fields = 'string int float boolean id date mail json object color list strict matrix old required __typename pet { ...P } pets { ...P }'
const pet = 'fragment P on Pet { __typename ... on Dog { name barks } ... on Cat { nick: name lives friends { __typename ... on Dog { name } } } }'
const done: Case[] = values.flatMap((data) => [
  { query: `query A($data: JSON) { everything(data: $data) { ${fields} nested { nested { required } } } } ${pet}`, variables: { data } },
  { query: 'query A($data: JSON) { before: __typename needed(data: $data) { required needed { required } } after: everything(data: $data) { string } }', variables: { data } },
])
done.push(
  { query: `mutation A($a: JSON, $b: JSON) { a: change(data: $a) { string } b: change(data: $b) { required } c: change(data: $a) { string } }`, variables: { a: { string: 'x' }, b: { required: null } } },
  { query: `query A($data: JSON) { everything(data: $data) { a: nested { string } a: nested { int b: nested { int } } ...F } } fragment F on Everything { a: nested { b: nested { string } } }`, variables: { data: { nested: { string: 's', int: 1, nested: { string: 't', int: 2 } } } } },
  { query: `query A($data: JSON) { everything(data: $data) { string @skip(if: true) int @include(if: false) id } }`, variables: { data: { id: 1 } } },
)
const ofType = '{ kind name ofType { kind name ofType { kind name ofType { kind name } } } }'
const about = [
  '{ __type(name: "Nope") { name } }', '{ __type { name } }', '{ __type(name: 1) { name } }', '{ __schema { nope } }', '{ __schema }', '{ Posts { __schema { __typename } } }', 'mutation { __schema { __typename } }',
  '{ __schema { __typename description queryType { name } mutationType { name kind } subscriptionType { name } } }',
  '{ __schema { types { kind name } } }',
  `{ __schema { directives { __typename name description isRepeatable locations args { name description defaultValue type ${ofType} isDeprecated deprecationReason } } } }`,
  ...['Post', 'Query', 'Pet', 'Color', 'Shape', 'JSON', 'String', 'DateTime', 'EmailAddress', 'Everything', '__Type', '__TypeKind', 'LocaleInputType', 'Post_where', 'mutationPostInput', 'Person_Posts'].map(
    (name) => `{ __type(name: "${name}") { __typename kind name description specifiedByURL fields { name description args { name defaultValue type ${ofType} } type ${ofType} isDeprecated deprecationReason } interfaces { name } possibleTypes { name } enumValues { __typename name description isDeprecated deprecationReason } inputFields { name defaultValue type ${ofType} isDeprecated } ofType { name } } }`,
  ),
  '{ __type(name: "Everything") { fields(includeDeprecated: true) { name isDeprecated deprecationReason } } }', '{ __type(name: "Color") { enumValues(includeDeprecated: true) { name isDeprecated deprecationReason } a: enumValues(includeDeprecated: null) { name } } }',
  'query A($a: Boolean, $b: String!) { __type(name: $b) { fields(includeDeprecated: $a) { name } } }',
]
const words = Array.from({ length: 12 }, (_, i) => `f${i}: __typename`)
const large: Case[] = [
  { query: `{ ${Array.from({ length: 130 }, (_, i) => `nope${i}`).join(' ')} }` },
  { query: `{ ${Array.from({ length: 11 }, (_, i) => `a${i}: Posts { docs { author { posts { docs { author { name } } } } } }`).join(' ')} }` },
  { query: `{ ${Array.from({ length: 60 }, (_, i) => `a${i}: Posts { docs { author { posts { docs { author { name } } } } } }`).join(' ')} }` },
  { query: `{ Posts { docs { layout { ... on Quote { ${words.join(' ')} } ... on Image { alt } } source { value { ... on Person { ${Array.from({ length: 95 }, (_, i) => `f${i}: posts { hasNextPage }`).join(' ')} } } } } } }` },
]
const cases: Case[] = [
  ...[...syntax, ...valid, ...rules, ...about].map((query) => ({ query })),
  ...given,
  ...done,
  ...large,
  { query: 'query A($a: Boolean, $b: String!) { __type(name: $b) { fields(includeDeprecated: $a) { name } } }', variables: { a: true, b: 'Everything' } },
]

const count = Number(process.argv[2] ?? 0)
if (count) {
  let seed = Number(process.argv[3] ?? 1)
  const random = (below: number) => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    return Math.floor((seed / 2 ** 32) * below)
  }
  const pick = <T>(items: T[]) => items[random(items.length)]!
  const split = (query: string) => query.match(/"""[^]*?"""|"(?:\\.|[^"\\\n])*"|\w+|\.\.\.|\s+|[^]/gu) ?? []
  const pool = cases.slice()
  const tokens = [...new Set(pool.flatMap(({ query }) => split(query)))].filter((token) => token.length < 40)
  cases.length = 0
  const leaves = [...values, ...inputs.flatMap(([, values]) => values), 'Dog', 'RED', '2020-01-01T00:00:00.000Z', 'a@b.ch', -0, 0.5, 1e21, 1e-7, '1e3', '\n', 'é😀'].filter((value) => typeof value !== 'object')
  const names = [...Object.keys(Everything.getFields()), ...Object.keys(Shape.getFields()), 'name', 'barks', 'lives', 'friends', '__typename']
  const value = (depth: number): unknown => {
    const kind = random(depth ? 6 : 3)
    if (kind < 3) return random(12) ? pick(leaves) : null
    if (kind === 3) return Array.from({ length: random(4) }, () => value(depth - 1))
    return Object.fromEntries(Array.from({ length: random(7) }, () => [pick(names), value(depth - 1)]))
  }
  const composites = [schema.getQueryType()!, ...['Everything', 'Pet', 'Dog', 'Cat', 'Post', 'Post_Layout', 'Quote', 'Image', 'Person'].map((name) => schema.getType(name))] as any[]
  const selections = (type: any, depth: number, first = 0): string => {
    const parts = Array.from({ length: 1 + random(4) }, (): string => {
      const kind = random(10)
      if (kind === 0) return `...F${first + random(4)}`
      if (kind === 1) {
        const other = random(3) ? type : pick(composites)
        return `... ${random(4) ? `on ${other.name} ` : ''}{ ${selections(other, depth - 1, first)} }`
      }
      const fields = type.getFields ? Object.values(type.getFields()).filter((field: any) => type.name !== 'Query' || own.has(field.name) || field.name === 'Posts') : []
      if (!fields.length || kind === 2) return `${random(3) ? '' : 'a: '}__typename`
      const field: any = pick(fields.slice(0, random(3) ? 6 : undefined))
      const alias = random(3) ? '' : `${pick(['a', 'b', 'string'])}: `
      const args = field.args.length && random(2) ? `(${pick(field.args as any[]).name}: ${pick(['1', '$a', '"a"', '$b', '{x: 1}', '{x: $a, y: 2}', '{y: 2, x: $a}'])})` : ''
      const inner = GraphQL.getNamedType(field.type)
      const isDeep = GraphQL.isCompositeType(inner)
      if (isDeep && depth <= 0) return '__typename'
      const directive = random(12) ? '' : ` @${pick(['skip', 'include'])}(if: ${pick(['true', 'false', '$c'])})`
      return `${alias}${field.name}${args}${directive}${isDeep ? ` { ${selections(inner, depth - 1, first)} }` : ''}`
    })
    return parts.join(' ')
  }
  while (cases.length < count) {
    if (!random(3)) {
      const fragments = [0, 1, 2, 3].filter(() => random(2)).map((name) => {
        const type = pick(composites)
        return ` fragment F${name} on ${type.name} { ${selections(type, 2, name + 1)} }`
      })
      const query = `query A${pick(['', '($a: Int)', '($a: Float, $b: String)', '($a: Int = 1, $b: JSON, $c: Boolean = false)'])} { ${selections(composites[0], 3)} }${fragments.join('')}`
      const variables = Object.fromEntries(['a', 'b', 'c'].filter(() => !random(4)).map((name) => [name, value(1)]))
      cases.push({ query, variables })
      continue
    }
    if (!random(3)) {
      const { query, operation } = pick([...done, ...given])
      const variables = Object.fromEntries(['a', 'b', 'data'].map((name) => [name, value(4)]))
      cases.push({ query, operation, variables })
      continue
    }
    const base = pick(pool)
    const parts = split(base.query)
    if (parts.length > 400 || !parts.length) continue
    for (let changes = 1 + random(2); changes; changes--) {
      const at = random(parts.length)
      const kind = random(4)
      if (kind === 0) parts.splice(at, 1)
      else if (kind === 1) parts.splice(at, 0, pick(parts))
      else if (kind === 2) parts[at] = pick(tokens)
      else {
        const other = split(pick(pool).query)
        const from = random(other.length)
        parts.splice(at, random(3), ...other.slice(from, from + 1 + random(12)))
      }
    }
    cases.push({ ...base, query: parts.join('') })
  }
}

for (const entry of cases) {
  console.log(JSON.stringify({ ...entry, answer: await run(entry) }))
}
process.exit()
