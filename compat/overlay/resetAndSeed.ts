import type { Payload } from 'payload'

import type { TestDataConfig } from '../__helpers/shared/clearAndSeed/testDataConfig.js'

import { resetAndSeed as resetReal } from '../__helpers/shared/clearAndSeed/resetAndSeed.js?real'
import { getServer } from './server.ts'
import { withoutTouching } from './touched.ts'

type Args = { alwaysSeed?: boolean; deleteOnly?: boolean; payload: Payload } & TestDataConfig

export const resetAndSeed = (args: Args) =>
  withoutTouching(async () => {
    if (process.env.CARGOHOLD_TARGET === 'payload') {
      return resetReal(args)
    }
    await getServer(args.payload.config).reset()
    if (process.env.CARGOHOLD_TARGET === 'mixed') {
      return resetReal({ ...args, alwaysSeed: true })
    }
    if (args.seed && !args.deleteOnly) {
      await args.seed(args.payload)
    }
  })
