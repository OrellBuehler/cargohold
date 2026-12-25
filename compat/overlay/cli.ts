import { runCLICommand as runReal } from '../__helpers/shared/runCLICommand.js'

export const runCLICommand: typeof runReal = async (...args) => {
  if (process.env.CARGOHOLD_TARGET === 'payload') {
    return runReal(...args)
  }
  throw new Error('The command line is not available when testing Cargohold yet')
}
