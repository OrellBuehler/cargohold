import path from 'node:path'

const payloadDir = path.resolve(process.env.PAYLOAD_CHECKOUT ?? `${import.meta.dir}/../../compat/.payload`)

const isCheck = process.argv.includes('--check')
const withoutCounterpart = ['build', 'generate:db-schema', 'generate:importmap', 'run']

Bun.plugin({
  name: 'without cloudflare',
  setup: ({ onLoad }) =>
    onLoad({ filter: /cloudflareWorkers\/index\.ts$/ }, () => ({
      contents: 'export const registerCloudflareWorkersShim = () => {}',
      loader: 'ts',
    })),
})

const source = `${payloadDir}/packages/payload/src`
const { addDefaultsToConfig } = await import(`${source}/config/defaults.ts`)
const builtin = await import(`${source}/exports/cliBuiltin.ts`)

const { createCLI } = await import(`${source}/cli/index.ts`)

const definitions = Object.entries<string>(addDefaultsToConfig({}).cli.commands)
  .filter(([name]) => !withoutCounterpart.includes(name))
  .map(([name, reference]): [string, any] => [name, builtin[reference.split('#')[1]!]])

const commands = definitions.map(([name, { cli, handler, input, schema, ...definition }]) => {
  const inputs = Object.entries<any>(cli).map(([field, override]) => [
    field,
    override === 'argument' ? { type: 'argument' } : { ...override, parse: override.parse?.name },
  ])
  return [name, { ...definition, cli: Object.fromEntries(inputs), schema }]
})

const program = await createCLI(
  { getConfig: async () => ({ cli: { commands: Object.fromEntries(definitions) } }) },
  { isJSON: false },
)
const help = (command: any) => {
  let text = ''
  command.configureOutput({ writeOut: (part: string) => (text += part) }).outputHelp()
  return text
}
const helps = [['', help(program)], ...program.commands.map((command: any) => [command.name(), help(command)])]

const cases = [
  'countDocuments --slug posts',
  'countDocuments --slug=posts --trash',
  '--no-json countDocuments --json --slug posts',
  'countDocuments --slug posts --override-access false',
  'countDocuments --slug posts --override-access=true',
  'countDocuments --slug posts --override-access yes',
  'countDocuments',
  'countDocuments --slug',
  'countDocuments --slug ""',
  'countDocuments posts',
  'countDocuments --slug posts more things',
  'countDocuments --slug posts --unknown',
  'countDocuments --slug posts --unknown value -x',
  'countDocuments --slug posts --lokale de',
  'countDocuments --slug posts --jsn',
  'countDocuments --slug posts -s',
  'countDocuments --slug posts -5',
  'countDocuments --slug posts --help',
  'countDocuments --slug posts --where {"title":{"equals":1}}',
  'countDocuments --slug posts --where {"title":{"equal":1}}',
  'countDocuments --slug posts --where {"and":[{"title":{"in":[1]}},{"or":1}]}',
  'countDocuments --slug posts --where [1]',
  'countDocuments --input {"slug":"posts","trash":true}',
  'countDocuments --input {"slug":"posts","trash":true} --slug pages',
  'countDocuments --input {"slug":"posts","collection":"posts","other":1}',
  'countDocuments --input {"slug":5,"trash":"yes"}',
  'countDocuments --input [1]',
  'countDocument --slug posts',
  'cuontDocuments',
  'migrate:rest',
  'nothing-like-it',
  '--unknown',
  '--jso',
  '--json',
  '--cron',
  'findDocuments --slug posts --depth 2 --limit 0x10 --page 1',
  'findDocuments --slug posts --depth 11',
  'findDocuments --slug posts --depth 1.5',
  'findDocuments --slug posts --depth many',
  'findDocuments --slug posts --depth -1',
  'findDocuments --slug posts --limit 0',
  'findDocuments --slug posts --no-pagination --draft',
  'findDocuments --slug posts --sort title --sort -createdAt --sort id',
  'findDocuments --slug posts --sort title',
  'findDocuments --slug posts --id 5 --fallback-locale false',
  'findDocuments --slug posts --id 5 --fallback-locale de',
  'findDocuments --slug posts --select {"title":true,"group":{"a":true}}',
  'findDocuments --slug posts --select {"title":true,"other":false}',
  'findDocuments --slug posts --select {"title":1}',
  'findDocuments --slug posts --joins {"a":{"limit":1,"sort":"b"},"c":false}',
  'findDocuments --slug posts --joins {"a":{"limit":"1"}}',
  'findDocuments --slug posts --populate {"users":{"name":true}}',
  'findDistinct --slug posts',
  'findDistinct --slug posts --field title',
  'deleteDocuments --slug posts',
  'deleteDocuments',
  'deleteDocuments --id 12345678901234567890 --slug posts',
  'deleteDocuments --input {"id":5,"slug":"posts"}',
  'createDocuments --slug posts --documents {"data":{"a":1}} --documents [{"data":{}},{"data":{},"file":"a.png"}]',
  'createDocuments --slug posts --documents []',
  'createDocuments --slug posts --documents [{"data":1},{"file":5},{"data":{},"more":1}]',
  'createDocuments --slug posts --documents {"data":{},"file":{"source":"externalURL","url":"https://example.com/a.png"}}',
  'createDocuments --slug posts --documents {"data":{},"file":{"source":"externalURL","url":"nothing"}}',
  'createDocuments --slug posts --documents {"data":{},"file":{"source":"other"}}',
  'createDocuments --slug posts --documents {"data":{}} --select {"a":true}',
  'createDocuments --slug posts --documents {"data":{}} --select {"a":true} --returning',
  'createDocuments --select {"a":true}',
  'updateDocument --slug posts --data {}',
  'updateDocument --slug posts --data {} --select {"a":true}',
  'updateDocument --slug posts --id 1 --data {"a":1} --file a.png',
  'updateDocument --slug posts --id 1 --data {"a":1} --file {"name":"b","source":"externalURL","url":"http://localhost/a"}',
  'duplicateDocument --slug posts --id 1 --selected-locales de,en --selected-locales fr',
  'getConfigInfo',
  'getConfigInfo more',
  'help countDocuments more',
  'jobs:run --limit 0',
  'jobs:run --limit 2 --handle-schedules --queue a',
  'migrate:create add-users --skip-empty',
  'migrate:create add-users --file a.json more',
  'migrate:create -- --add',
  'migrate:create --force-accept-warning add-users',
  'migrate:create --migration-name a',
]

const split = (text: string) => (text.match(/[^\s"]+(?:"[^"]*"[^\s"]*)*|"[^"]*"/g) ?? []).map((part) => (part === '""' ? '' : part))
const echoes = definitions.map(([name, definition]) => [
  name,
  { ...definition, handler: ({ args }: any) => ({ result: args }) },
])
const runtime = {
  getConfig: async () => ({ cli: { commands: Object.fromEntries(echoes) } }),
  markScheduled: () => {},
}
const { normalizeHelpArguments } = await import(`${source}/cli/program/normalizeHelpArguments.ts`)
const { getCLIErrorOutput } = await import(`${source}/cli/runtime/output.ts`)
const answers = []
for (const text of cases) {
  process.argv = ['node', 'payload', '--json', ...split(text)]
  const program = await createCLI(runtime, { isJSON: true })
  let stdout = ''
  let stderr = ''
  for (const command of [program, ...program.commands]) {
    command.configureOutput({
      writeErr: (part: string) => (stderr += part),
      writeOut: (part: string) => (stdout += part),
    })
  }
  try {
    await program.parseAsync(normalizeHelpArguments({ args: process.argv, cli: program }))
  } catch (error: any) {
    if (error.exitCode !== 0) {
      stdout = JSON.stringify(getCLIErrorOutput({ error }))
    }
  }
  const answer = JSON.parse(stdout)
  delete answer.error?.inputSchema
  const message = stderr.split('\n\nUsage: ')[0]!.trimEnd()
  answers.push({ arguments: process.argv.slice(2), answer, ...(message ? { message } : {}) })
}

let isSame = true
for (const [file, entries] of [
  ['src/commands.json', Object.fromEntries(commands)],
  ['src/tests/help.json', Object.fromEntries(helps)],
  ['src/tests/answers.json', answers],
] as const) {
  const content = `${JSON.stringify(entries, null, 2)}\n`
  const target = Bun.file(path.join(import.meta.dir, file))
  if (!isCheck) {
    await target.write(content)
  } else if ((await target.text()) !== content) {
    isSame = false
  }
}
if (!isSame) {
  console.error('The commands are not the same as in Payload, run bun crates/cli/update.ts')
  process.exit(1)
}
