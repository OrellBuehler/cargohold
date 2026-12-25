import type { Payload } from 'payload'

import type { TestDataConfig } from '../__helpers/shared/clearAndSeed/testDataConfig.js'

import { resetAndSeed as resetReal } from '../__helpers/shared/clearAndSeed/resetAndSeed.js?real'
import { empty } from './empty.ts'
import { getServer } from './server.ts'
import { withoutTouching } from './touched.ts'
import { recording } from './transcript.ts'

type Args = { alwaysSeed?: boolean; deleteOnly?: boolean; payload: Payload } & TestDataConfig

export const resetAndSeed = (args: Args) =>
  withoutTouching(async () => {
    const target = process.env.CARGOHOLD_TARGET
    if (target === 'payload' && !recording) {
      return resetReal(args)
    }
    if (target !== 'payload') {
      await getServer(args.payload.config).reset()
    }
    if (target !== 'cargohold') {
      await empty(args.payload, args.suite)
    }
    if (args.seed && !args.deleteOnly) {
      await args.seed(args.payload)
    }
  })
