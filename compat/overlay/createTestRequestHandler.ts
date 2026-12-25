import type { SanitizedConfig } from 'payload'

import { createTestRequestHandler as createReal } from '../__helpers/shared/createTestRequestHandler.js?real'
import { isRealTurn } from './mixed.ts'
import { getServer } from './server.ts'
import { recording, recordResponse } from './transcript.ts'

type Args = { isGraphQL?: boolean; request: Request; slug?: string[] }

export const createTestRequestHandler = ({ config }: { config: SanitizedConfig }) => {
  const target = process.env.CARGOHOLD_TARGET
  const real = target === 'cargohold' ? undefined : createReal({ config })

  return (args: Args): Promise<Response> => {
    const useReal = target === 'payload' || (target === 'mixed' && isRealTurn())
    const response = useReal ? real!(args) : getServer(config).send(args.request)
    return recording ? recordResponse(args.request, response) : response
  }
}
