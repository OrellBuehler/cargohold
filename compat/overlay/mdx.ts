import { spawnSync } from 'node:child_process'

import * as real from '../lexical-mdx/mdx/hooks.ts'
import { environment } from './server.ts'
import { markTouched } from './touched.ts'

const notPorted = 3

const convert = (input: object, runReal: () => any) => {
  const { status, stderr, stdout } = spawnSync(
    process.env.CARGOHOLD_TESTAPP!,
    ['lexical-mdx', '--markdown'],
    { encoding: 'utf8', env: environment(), input: JSON.stringify(input) },
  )
  if (status === notPorted) {
    return runReal()
  }
  markTouched()
  if (status !== 0) {
    throw new Error(stderr)
  }
  return JSON.parse(stdout)
}

export const editorJSONToMDX: typeof real.editorJSONToMDX = (args) =>
  convert({ state: args.editorState }, () => real.editorJSONToMDX(args))

export const mdxToEditorJSON: typeof real.mdxToEditorJSON = (args) =>
  convert({ mdx: args.mdxWithFrontmatter }, () => real.mdxToEditorJSON(args))
