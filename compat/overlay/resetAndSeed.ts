import type { Payload } from 'payload'

import type { TestDataConfig } from '../__helpers/shared/clearAndSeed/testDataConfig.js'

import { resetAndSeed as resetReal } from '../__helpers/shared/clearAndSeed/resetAndSeed.js?real'
import { getServer } from './server.ts'

type Args = { alwaysSeed?: boolean; deleteOnly?: boolean; payload: Payload } & TestDataConfig

export const resetAndSeed = async (args: Args) => {
  const target = process.env.CARGOHOLD_TARGET
  if (target !== 'payload') {
    await getServer(args.payload.config).reset()
  }
  if (target !== 'cargohold') {
    return resetReal({ ...args, alwaysSeed: true })
  }
  if (args.seed && !args.deleteOnly) {
    await args.seed(args.payload)
  }
}
