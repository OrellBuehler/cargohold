import { mkdir, readdir, readFile, rm } from 'node:fs/promises'
import path from 'node:path'
import { parseArgs, promisify } from 'node:util'
import { brotliCompress, gzip } from 'node:zlib'

const { values: options } = parseArgs({
  options: {
    components: { type: 'string' },
    development: { default: false, type: 'boolean' },
    out: { default: path.join(import.meta.dir, 'dist'), type: 'string' },
    styles: { multiple: true, type: 'string' },
  },
})

const source = path.join(import.meta.dir, 'src')
const out = path.resolve(options.out)

const components: Record<string, string> = options.components
  ? await Bun.file(options.components).json()
  : {}

const entry = path.join(import.meta.dir, 'main.ts')

const entrySource = `
import { setAppComponents } from ${JSON.stringify(path.join(source, 'components.ts'))}
import { start } from ${JSON.stringify(path.join(source, 'index.tsx'))}
${(options.styles ?? []).map((file) => `import ${JSON.stringify(path.resolve(file))}`).join('\n')}

setAppComponents({
${Object.entries(components)
  .map(([name, file]) => {
    const index = file.lastIndexOf('#')
    const from = JSON.stringify(path.resolve(file.slice(0, index)))
    const exportName = JSON.stringify(file.slice(index + 1))
    return `  ${JSON.stringify(name)}: () => import(${from}).then((module) => module[${exportName}]),`
  })
  .join('\n')}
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

const packages = new Set(['react', 'react-dom', '@payloadcms/ui', '@payloadcms/translations', 'payload'])

const samePackages: Bun.BunPlugin = {
  name: 'one copy of the panel packages',
  setup(build) {
    build.onResolve({ filter: /^[^./]/ }, ({ importer, path: name }) => {
      const parts = name.split('/')
      const owner = name.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0]!
      if (packages.has(owner) && !importer.startsWith(import.meta.dir)) {
        return { path: Bun.resolveSync(name, import.meta.dir) }
      }
    })
  },
}

const lexical = path.join(import.meta.dir, 'node_modules/@payloadcms/richtext-lexical/dist')

const replacements: Bun.BunPlugin = {
  name: 'browser versions of server modules',
  setup(build) {
    build.onResolve({ filter: /^crypto$|\/payloadPopulateFn\.js$/ }, () => ({
      path: path.join(source, 'replacements.ts'),
    }))
    build.onResolve({ filter: /^@payloadcms\/ui\/rsc$/ }, () => ({
      path: Bun.resolveSync('@payloadcms/ui', import.meta.dir),
    }))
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
    plugins: [replacements, absoluteURLs, fontFiles, samePackages, lexicalStyles],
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
