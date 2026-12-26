import { execFile } from 'node:child_process'
import path from 'node:path'
import { promisify } from 'node:util'

const cwd = path.resolve(import.meta.dirname, '../../..')

/**
 * Runs a command of the Rust app. It skips the access rules, like Payload's Local API.
 */
export async function runInApp(name: string, options: Record<string, unknown>) {
  const { stdout } = await promisify(execFile)(
    'cargo',
    ['run', '--quiet', '--', name, '--json', '--input', JSON.stringify(options)],
    { cwd },
  )
  return JSON.parse(stdout).result
}
