import { isBuiltin } from 'node:module'
import path from 'node:path'

import { isReplaced } from './plugins.ts'

export type Component = string | { browserSafe?: boolean; component: string }

export type Finding = { file: string; line: number; reason: string }

export type Review = { browserSafe: boolean; files: string[]; findings: Finding[]; name: string }

const sources = /\.[cm]?[jt]sx?$/

const serverOnlyPackages =
  /^(server-only|@payload-config|payload|payload\/node|next\/(cache|headers|server)(\.js)?)$/

const rules: [RegExp, string][] = [
  [/\bprocess\.env\b(?!\.(NEXT_PUBLIC_\w+|NODE_ENV)\b)/g, 'reads environment variables'],
  [/\boverrideAccess\b(?!\s*:\s*false\b)/g, 'may skip access checks'],
  [
    /\bpayload\.(db|decrypt|email|encrypt|jobs|kv|secret|sendEmail)\b/g,
    'uses a part of Payload that only the server has',
  ],
]

const ownPackages = /^(payload|@payloadcms\/[\w-]+)(\/|$)/

const importsOf = (file: string, text: string) => {
  const loader = /\.[cm]?ts$/.test(file) ? 'ts' : 'tsx'
  return new Bun.Transpiler({ loader }).scanImports(text)
}

export const directiveOf = (text: string) =>
  text.match(/^(?:\s|\/\/.*|\/\*[^]*?\*\/)*['"](use client|use server)['"]/)?.[1]

const lineOf = (text: string, index: number) => text.slice(0, index).split('\n').length

const resolve = (name: string, folder: string) => {
  try {
    return Bun.resolveSync(name, folder)
  } catch {
    return undefined
  }
}

export const split = (component: Component, folder: string) => {
  const target = typeof component === 'string' ? component : component.component
  const index = target.lastIndexOf('#')
  const name = target.slice(0, index)
  const file = resolve(path.resolve(folder, name), folder) ?? Bun.resolveSync(name, folder)
  return { exportName: target.slice(index + 1), file }
}

const packageOf = (file: string) => file.match(/^.*\/node_modules\/(@[^/]+\/)?[^/]+\//)?.[0]

const isFromPayload = (file: string) => /\/node_modules\/@payloadcms\/[^/]+\/$/.test(packageOf(file) ?? '')

const onlyPassesOn = (text: string) =>
  !text
    .replace(/\/\*[^]*?\*\/|^\s*\/\/.*$/gm, '')
    .replace(/\bexport\s*(type\s*)?(\{[^}]*\}|\*(\s*as\s+\w+)?)\s*from\s*(['"])[^'"]+\4;?/g, '')
    .trim()

const inspect = async (file: string, files: Set<string>, seen: Set<string>): Promise<Finding[]> => {
  const isOutside = packageOf(file) !== packageOf([...seen][0] ?? file)
  if (seen.has(file) || isOutside || isReplaced(file)) {
    return []
  }
  seen.add(file)
  if (!sources.test(file)) {
    files.add(file)
    return []
  }
  const text = await Bun.file(file).text()
  const directive = directiveOf(text)
  if (directive === 'use client') {
    return []
  }
  if (!onlyPassesOn(text)) {
    files.add(file)
  }
  if (directive === 'use server') {
    return [{ file, line: 1, reason: 'has server functions, which need a port to endpoints' }]
  }
  const findings = rules.flatMap(([pattern, reason]) =>
    [...text.matchAll(pattern)].map(({ index }) => ({ file, line: lineOf(text, index), reason })),
  )
  const lines = text.split('\n')
  for (const { path: name } of importsOf(file, text)) {
    const isNamed = (line: string) => line.includes(`'${name}'`) || line.includes(`"${name}"`)
    if (!lines.some(isNamed)) {
      continue
    }
    const line = lines.findIndex((line) => isNamed(line) && !/^\s*import type/.test(line)) + 1
    if (isBuiltin(name) || serverOnlyPackages.test(name)) {
      findings.push({ file, line, reason: `imports ${name}, which belongs to the server` })
      continue
    }
    if (ownPackages.test(name)) {
      continue
    }
    const target = resolve(name, path.dirname(file))
    if (target) {
      findings.push(...(await inspect(target, files, seen)))
    } else {
      findings.push({ file, line, reason: `imports ${name}, which was not found` })
    }
  }
  return findings
}

export const review = async (
  components: Record<string, Component>,
  folder: string,
): Promise<Review[]> => {
  const reviews = await Promise.all(
    Object.entries(components).map(async ([name, component]) => {
      const files = new Set<string>()
      const { file } = split(component, folder)
      const findings = await inspect(file, files, new Set())
      const isMarked = typeof component !== 'string' && component.browserSafe === true
      const browserSafe = isMarked || isFromPayload(file)
      return { name, browserSafe, files: [...files], findings }
    }),
  )
  return reviews.filter(({ files }) => files.length)
}

const relative = (file: string) => path.relative(process.cwd(), file)

export const describe = ({ files, findings, name }: Review) =>
  [
    `  ${name}: ${files.map(relative).join(', ')}`,
    ...findings.map(({ file, line, reason }) => `      ${relative(file)}:${line} ${reason}`),
  ].join('\n')
