import { mkdir, readdir, readFile, rm } from 'node:fs/promises'
import path from 'node:path'
import { parseArgs, promisify } from 'node:util'
import { brotliCompress, gzip } from 'node:zlib'

import { type Component, describe, directiveOf, review, split } from './review.ts'

if (!process.execArgv.includes('--no-install')) {
  const command = [process.execPath, '--no-install', ...process.argv.slice(1)]
  process.exit(Bun.spawnSync(command, { stdio: ['inherit', 'inherit', 'inherit'] }).exitCode)
}

const { values: options } = parseArgs({
  options: {
    components: { type: 'string' },
    development: { default: false, type: 'boolean' },
    list: { default: false, type: 'boolean' },
    out: { default: path.join(import.meta.dir, 'dist'), type: 'string' },
    styles: { multiple: true, type: 'string' },
  },
})

const source = path.join(import.meta.dir, 'src')
const out = path.resolve(options.out)

const components: Record<string, Component> = options.components
  ? await Bun.file(options.components).json()
  : {}

const folder = path.dirname(path.resolve(options.components ?? '.'))

const entry = path.join(import.meta.dir, 'main.ts')

const reviews = await review(components, folder)
if (options.list) {
  console.log(JSON.stringify(reviews, null, 2))
  process.exit(0)
}
const unchecked = reviews.filter(({ browserSafe }) => !browserSafe)
if (unchecked.length) {
  console.error(`These components run on the server in Payload. Here they would run in the browser, where
anyone can read their code, also without a login:

${unchecked.map(describe).join('\n')}

Check the files. Then mark each component in ${options.components}:
  "${unchecked[0]!.name}": { "component": "…", "browserSafe": true }`)
  process.exit(1)
}
const withFindings = reviews.filter(({ findings }) => findings.length)
if (withFindings.length) {
  console.warn(`Marked as safe for the browser, but look again:\n${withFindings.map(describe).join('\n')}`)
}

const onServer = new Set(reviews.map(({ name }) => name))

const appComponents = Object.entries(components).map(([name, target]) => {
  const { exportName, file } = split(target, folder)
  const load = `import(${JSON.stringify(file)})`
  const component = `module[${JSON.stringify(exportName)}]`
  const result = onServer.has(name) ? `serverComponent(${component})` : component
  return `  ${JSON.stringify(name)}: () => ${load}.then((module) => ${result}),`
})

const entrySource = `
import { setAppComponents } from ${JSON.stringify(path.join(source, 'components.ts'))}
import { start } from ${JSON.stringify(path.join(source, 'index.tsx'))}
import { serverComponent } from ${JSON.stringify(path.join(source, 'serverComponent.tsx'))}
${(options.styles ?? []).map((file) => `import ${JSON.stringify(path.resolve(file))}`).join('\n')}

setAppComponents({
${appComponents.join('\n')}
})

void start()
`

const shared = {
  define: {
    'process.env': 'cargoholdEnv',
    'process.env.NODE_ENV': JSON.stringify(options.development ? 'development' : 'production'),
  },
  env: 'NEXT_PUBLIC_*',
  minify: !options.development,
  naming: { asset: '[name].[hash].[ext]', chunk: '[name]-[hash].[ext]', entry: '[name]-[hash].[ext]' },
  target: 'browser',
} as const

const packages = new Set([
  '@payloadcms/richtext-lexical',
  '@payloadcms/translations',
  '@payloadcms/ui',
  'lexical',
  'payload',
  'react',
  'react-dom',
])

const isShared = (owner: string) => packages.has(owner) || owner.startsWith('@lexical/')

const samePackages: Bun.BunPlugin = {
  name: 'one copy of the panel packages',
  setup(build) {
    build.onResolve({ filter: /^[^./]/ }, ({ importer, path: name }) => {
      const parts = name.split('/')
      const owner = name.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0]!
      if (isShared(owner) && !importer.startsWith(import.meta.dir)) {
        return { path: Bun.resolveSync(name, import.meta.dir) }
      }
    })
  },
}

const lexical = path.join(import.meta.dir, 'node_modules/@payloadcms/richtext-lexical/dist')

const replacements: Bun.BunPlugin = {
  name: 'browser versions of server modules',
  setup(build) {
    build.onResolve({ filter: /^(node:)?crypto$|\/payloadPopulateFn\.js$/ }, () => ({
      path: path.join(source, 'replacements.ts'),
    }))
    build.onResolve({ filter: /^@payloadcms\/ui\/(rsc|views\/\w+)$/ }, ({ importer }) =>
      importer.startsWith(source) ? undefined : { path: path.join(source, 'rsc.tsx') },
    )
    build.onResolve({ filter: /^next\/navigation(\.js)?$/ }, () => ({
      path: path.join(source, 'navigation.ts'),
    }))
  },
}

const pluginComponents: Bun.BunPlugin = {
  name: 'components of plugins that load data on the server, which is Rust here',
  setup(build) {
    build.onLoad({ filter: /\/plugin-multi-tenant\/(dist|src)\/providers\/TenantSelectionProvider\/index\.(js|tsx)$/ }, () => ({
      contents: `
import { TenantSelectionProviderClient } from './index.client.js'

export const TenantSelectionProvider = (props) => (
  <TenantSelectionProviderClient
    initialHasAccessToAllTenants={props.initialHasAccessToAllTenants}
    initialTenantOptions={props.initialTenantOptions}
    initialValue={props.initialValue}
    tenantsCollectionSlug={props.tenantsCollectionSlug}
  >
    {props.children}
  </TenantSelectionProviderClient>
)
`,
      loader: 'tsx',
    }))
    build.onLoad({ filter: /\/plugin-multi-tenant\/(dist|src)\/components\/GlobalViewRedirect\/index\.(js|ts)$/ }, () => ({
      contents: 'export const GlobalViewRedirect = () => null',
      loader: 'js',
    }))
    build.onLoad({ filter: /\/plugin-mcp\/(dist|src)\/views\/Authorize\/index\.(js|tsx)$/ }, () => ({
      contents: `
import { FormHeader, Logo, MinimalTemplate } from '@payloadcms/ui/rsc'

import { AllowButtons } from './AllowButtons/index.js'
import './index.css'

const restartSignIn = 'Start the sign-in again from your MCP client.'

const errors = {
  expired: { description: restartSignIn, heading: 'This sign-in request expired' },
  forbidden: {
    description: 'Ask an admin of this app if you need access.',
    heading: "Your account can't use MCP clients",
  },
  'invalid-link': { description: restartSignIn, heading: 'This sign-in link is invalid' },
}

export const MCPAuthorizeView = ({ consent, error }) => (
  <MinimalTemplate className="mcp-authorize">
    <div className="mcp-authorize__brand">
      <Logo />
    </div>
    <div lang="en">
      {consent ? (
        <>
          <FormHeader
            description={\`It will be able to use this app's MCP tools as \${consent.account}, and you will return to \${consent.returnHost}.\`}
            heading={\`Allow \${consent.clientName} to use your account?\`}
          />
          <form action={consent.action} method="post">
            <input name="consent" type="hidden" value={consent.value} />
            <AllowButtons />
          </form>
        </>
      ) : (
        <FormHeader {...errors[error]} />
      )}
    </div>
  </MinimalTemplate>
)
`,
      loader: 'tsx',
    }))
  },
}

const serverFunctions: Bun.BunPlugin = {
  name: 'server functions of the app, which only exist in Rust',
  setup(build) {
    const transpiler = new Bun.Transpiler({ loader: 'tsx' })
    build.onLoad({ filter: /^(?!.*\/node_modules\/).*\.[jt]sx?$/ }, async ({ path: file }) => {
      const text = file === entry ? '' : await Bun.file(file).text()
      if (directiveOf(text) !== 'use server') {
        return
      }
      const functions = transpiler.scan(text).exports.map((name) => {
        const message = `${name} of ${path.basename(file)} is a server function. Port it to an endpoint.`
        const value = `async () => { throw new Error(${JSON.stringify(message)}) }`
        return name === 'default' ? `export default ${value}` : `export const ${name} = ${value}`
      })
      return { contents: functions.join('\n'), loader: 'js' }
    })
  },
}

const absoluteURLs: Bun.BunPlugin = {
  name: 'leave absolute addresses in styles alone',
  setup(build) {
    build.onResolve(
      { filter: /^\/.*\.(avif|gif|jpe?g|png|svg|webp|woff2?)$/ },
      ({ path: url }) => ({ external: true, path: url }),
    )
  },
}

const fonts = new Map<string, string>()

const fontFiles: Bun.BunPlugin = {
  name: 'fonts as files of their own',
  setup(build) {
    build.onResolve({ filter: /^\.\.?\/.*\.woff2$/ }, async ({ importer, path: url }) => {
      const file = path.resolve(path.dirname(importer), url)
      const hash = Bun.hash(await Bun.file(file).bytes()).toString(36).slice(0, 8)
      const name = `${path.basename(file, '.woff2')}-${hash}.woff2`
      fonts.set(name, file)
      return { external: true, path: `./${name}` }
    })
  },
}

const lexicalStyles: Bun.BunPlugin = {
  name: 'styles of the rich text editor without a second copy of the panel styles',
  setup(build) {
    build.onLoad({ filter: /richtext-lexical\/dist\/field\/bundled\.css$/ }, () => ({
      contents: [...new Bun.Glob('**/*.css').scanSync(lexical)]
        .filter((file) => file !== 'field/bundled.css')
        .sort()
        .map((file) => `@import ${JSON.stringify(path.join(lexical, file))};`)
        .join('\n'),
      loader: 'css',
    }))
  },
}

const existing = await readdir(out).catch(() => [])
const lastPage = await readFile(path.join(out, 'index.html'), 'utf8').catch(() => '')
if (existing.length && !lastPage.includes('id="cargohold"')) {
  throw new Error(`${out} holds other files. Choose an empty or new folder with --out.`)
}
await rm(out, { force: true, recursive: true })
await mkdir(out, { recursive: true })

const results = await Promise.all([
  Bun.build({
    ...shared,
    entrypoints: [entry],
    files: { [entry]: entrySource },
    outdir: out,
    plugins: [replacements, pluginComponents, serverFunctions, absoluteURLs, fontFiles, samePackages, lexicalStyles],
    root: import.meta.dir,
    splitting: true,
  }),
  Bun.build({
    ...shared,
    entrypoints: [path.join(source, 'theme.ts')],
    format: 'iife',
  }),
])

const [{ outputs }, theme] = results
for (const [name, file] of fonts) {
  await Bun.write(path.join(out, name), Bun.file(file))
}
const entries = outputs
  .filter(({ kind, path: file }) => kind === 'entry-point' || file.endsWith('.css'))
  .map((output) => path.basename(output.path))
const find = (name: string, extension: string) =>
  entries.find((file) => file.startsWith(`${name}-`) && file.endsWith(extension)) ?? ''

const inlineTheme = (await theme.outputs[0]!.text()).trim().replaceAll('</', '<\\/')
const html = (await Bun.file(path.join(source, 'index.html')).text())
  .replace('%INLINE:theme%', () => inlineTheme)
  .replace(/%SCRIPT:(\w+)%/g, (_, name) => find(name, '.js'))
  .replace(/%STYLE:(\w+)%/g, (_, name) => find(name, '.css'))
  .replace(/%FONT:([\w-]+)%/g, (_, name) =>
    [...fonts.keys()].find((file) => file.startsWith(name))!,
  )
await Bun.write(path.join(out, 'index.html'), html)

if (!options.development) {
  await Promise.all(
    outputs.map(async ({ path: file }) => {
      if (!/\.(css|js)$/.test(file)) {
        return
      }
      const content = await Bun.file(file).bytes()
      await Bun.write(`${file}.br`, await promisify(brotliCompress)(content))
      await Bun.write(`${file}.gz`, await promisify(gzip)(content, { level: 9 }))
    }),
  )
}

const total = outputs.reduce((sum, output) => sum + output.size, 0)
console.log(`${outputs.length} files, ${(total / 1024 / 1024).toFixed(1)} MB in ${out}`)
