import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import ts from 'typescript'

export const sources = /\.[cm]?[jt]sx?$/

const resolveFile = (specifier, from) => {
  const target = path.resolve(path.dirname(from), specifier)
  const base = target.replace(/\.[cm]?jsx?$/, '')
  return [target, `${base}.ts`, `${base}.tsx`, `${target}/index.ts`, `${target}/index.tsx`].find(
    (file) => sources.test(file) && existsSync(file),
  )
}

const parsed = new Map()

export const parse = (file) => {
  const known = parsed.get(file)
  if (known) {
    return known
  }
  const source = ts.createSourceFile(file, readFileSync(file, 'utf8'), ts.ScriptTarget.Latest)
  const first = source.statements[0]
  const isClient =
    !!first &&
    ts.isExpressionStatement(first) &&
    ts.isStringLiteral(first.expression) &&
    first.expression.text === 'use client'
  const names = new Map()
  const stars = []
  const has = (node, kind) => node.modifiers?.some((modifier) => modifier.kind === kind)
  for (const node of source.statements) {
    if (ts.isExportDeclaration(node)) {
      if (node.isTypeOnly) {
        continue
      }
      const from = node.moduleSpecifier?.text
      if (!node.exportClause) {
        stars.push(from)
      } else if (ts.isNamedExports(node.exportClause)) {
        for (const element of node.exportClause.elements) {
          if (!element.isTypeOnly) {
            names.set(element.name.text, { from, name: (element.propertyName ?? element.name).text })
          }
        }
      } else {
        names.set(node.exportClause.name.text, {})
      }
    } else if (ts.isExportAssignment(node)) {
      names.set('default', {})
    } else if (has(node, ts.SyntaxKind.ExportKeyword) && !has(node, ts.SyntaxKind.DeclareKeyword)) {
      if (has(node, ts.SyntaxKind.DefaultKeyword)) {
        names.set('default', {})
      } else if (ts.isVariableStatement(node)) {
        for (const { name } of node.declarationList.declarations) {
          if (ts.isIdentifier(name)) {
            names.set(name.text, {})
          }
        }
      } else if (
        ts.isFunctionDeclaration(node) ||
        ts.isClassDeclaration(node) ||
        ts.isEnumDeclaration(node)
      ) {
        names.set(node.name.text, {})
      }
    }
  }
  const result = { isClient, names, stars }
  parsed.set(file, result)
  return result
}

export const exportsOf = (file) => {
  const { names, stars } = parse(file)
  const all = new Map([...names].map(([name, origin]) => [name, originOf(file, name, origin)]))
  for (const from of stars) {
    const target = from.startsWith('.') && resolveFile(from, file)
    if (target) {
      for (const [name, origin] of exportsOf(target)) {
        if (name !== 'default' && !all.has(name)) {
          all.set(name, origin)
        }
      }
    }
  }
  return all
}

const originOf = (file, name, origin) => {
  const target = origin.from?.startsWith('.') && resolveFile(origin.from, file)
  return target
    ? (exportsOf(target).get(origin.name) ?? `${target}#${origin.name}`)
    : `${file}#${origin.name ?? name}`
}
