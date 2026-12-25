import execa from 'execa'
import { parseArgsStringToArgv } from 'string-argv'

import { runCLICommand as runReal } from '../__helpers/shared/runCLICommand.js'
import { isRealTurn } from './mixed.ts'
import { appName, environment } from './server.ts'
import { markMissing, markTouched } from './touched.ts'

export const runCLICommand: typeof runReal = async (input, options) => {
  const target = process.env.CARGOHOLD_TARGET
  if (target === 'payload' || (target === 'mixed' && isRealTurn())) {
    return runReal(input, options)
  }

  markTouched()
  const { command, reject = true } = typeof input === 'string' ? { command: input } : input
  const { exitCode, stderr, stdout } = await execa(
    process.env.CARGOHOLD_TESTAPP!,
    [appName(options.configPath), '--cli', '--', ...parseArgsStringToArgv(command)],
    { cwd: options.cwd, env: environment(), reject },
  )
  if (`${stdout}${stderr}`.includes('is not implemented yet')) {
    markMissing()
  }
  return { exitCode, stderr, stdout }
}
