import type { Payload, SanitizedConfig } from 'payload'

import { getPayload as getRealPayload } from 'payload'

import { getLogger } from '../../packages/payload/src/utilities/logger.js'
import { isRealTurn } from './mixed.ts'
import { recordSchema } from './rows.ts'
import { Server, setServer } from './server.ts'
import { recordCalls, recording, withMethods } from './transcript.ts'

type Options = {
  config: Promise<SanitizedConfig> | SanitizedConfig
  configPath?: null | string
  cron?: boolean
}

const payloadMethods = [
  'auth',
  'count',
  'countGlobalVersions',
  'countVersions',
  'create',
  'delete',
  'duplicate',
  'find',
  'findByID',
  'findDistinct',
  'findGlobal',
  'findGlobalVersionByID',
  'findGlobalVersions',
  'findOne',
  'findVersionByID',
  'findVersions',
  'forgotPassword',
  'login',
  'renameFile',
  'resetPassword',
  'restoreGlobalVersion',
  'restoreVersion',
  'sendEmail',
  'unlock',
  'update',
  'updateGlobal',
  'validate',
  'validateGlobal',
  'verifyEmail',
]

const jobMethods = ['cancel', 'cancelByID', 'handleSchedules', 'queue', 'run', 'runByID']

const databaseMethods = [
  'beginTransaction',
  'commitTransaction',
  'copy',
  'count',
  'countGlobalVersions',
  'countVersions',
  'create',
  'createGlobal',
  'createGlobalVersion',
  'createVersion',
  'deleteMany',
  'deleteOne',
  'deleteVersions',
  'find',
  'findDistinct',
  'findGlobal',
  'findGlobalVersions',
  'findOne',
  'findVersions',
  'queryDrafts',
  'rollbackTransaction',
  'updateGlobal',
  'updateGlobalVersion',
  'updateJobs',
  'updateMany',
  'updateOne',
  'updateVersion',
  'upsert',
]

const databases: Record<string, object> = {
  postgres: { name: 'postgres', defaultIDType: 'number', packageName: '@payloadcms/db-postgres' },
  sqlite: { name: 'sqlite', defaultIDType: 'number', packageName: '@payloadcms/db-sqlite' },
  mongodb: { name: 'mongoose', defaultIDType: 'text', packageName: '@payloadcms/db-mongodb' },
}

const strict = <T extends object>(name: string, known: T): T =>
  new Proxy(known, {
    get(target, key, receiver) {
      if (key in target || typeof key === 'symbol' || key === 'then' || key === 'toJSON') {
        return Reflect.get(target, key, receiver)
      }
      throw new Error(`${name}.${key} is not available when testing Cargohold`)
    },
  })

const getCargohold = async (
  { config: configOrPromise, configPath }: Options,
  environment: Record<string, string> = {},
): Promise<Payload> => {
  if (!configPath) {
    throw new Error('getPayload without a config file is not available when testing Cargohold')
  }

  const config = await configOrPromise
  const server = await Server.start(configPath, environment)
  setServer(config, server)

  const remote = (target: 'db' | 'payload', methods: string[], prefix = '') =>
    Object.fromEntries(
      methods.map((method) => [
        method,
        (args?: unknown) => server.call(target, prefix + method, args),
      ]),
    )

  return strict('payload', {
    ...remote('payload', payloadMethods),
    blocks: Object.fromEntries(config.blocks.map((block) => [block.slug, block])),
    collections: Object.fromEntries(
      config.collections.map((collection) => [
        collection.slug,
        {
          config: collection,
          customIDType: collection.flattenedFields.find((field) => field.name === 'id')?.type,
        },
      ]),
    ),
    config,
    db: strict('payload.db', {
      ...databases[process.env.PAYLOAD_DATABASE!],
      ...remote('db', databaseMethods),
    }),
    destroy: () => server.stop(),
    globals: { config: config.globals },
    jobs: strict('payload.jobs', remote('payload', jobMethods, 'jobs.')),
    kv: strict('payload.kv', {
      clear: () => server.call('payload', 'kv.clear', undefined),
      delete: (key: string) => server.call('payload', 'kv.delete', { key }),
      get: (key: string) => server.call('payload', 'kv.get', { key }),
      has: (key: string) => server.call('payload', 'kv.has', { key }),
      keys: () => server.call('payload', 'kv.keys', undefined),
      set: (key: string, value: unknown) => server.call('payload', 'kv.set', { key, value }),
    }),
    logger: getLogger('payload', config.logger),
  }) as unknown as Payload
}

const alternate = (real: any, cargohold: any) => {
  const owners = new Map<unknown, any>()

  const mix = (realPart: any, cargoholdPart: any, methods: string[]) =>
    withMethods(realPart, methods, (key) => async (args?: any) => {
      const transaction =
        key === 'commitTransaction' || key === 'rollbackTransaction'
          ? await args
          : await args?.req?.transactionID
      const owner = owners.get(transaction) ?? (isRealTurn() ? realPart : cargoholdPart)
      const result = await owner[key](args)
      if (key === 'beginTransaction') {
        owners.set(result, owner)
      }
      return result
    })

  return Object.assign(mix(real, cargohold, payloadMethods), {
    db: mix(real.db, cargohold.db, databaseMethods),
    destroy: async () => {
      await cargohold.destroy()
      await real.destroy()
    },
    jobs: mix(real.jobs, cargohold.jobs, jobMethods),
  })
}

export const getPayload = async (options: Options): Promise<Payload> => {
  const { configPath: _configPath, ...realOptions } = options
  let payload: Payload

  if (process.env.CARGOHOLD_TARGET === 'cargohold') {
    payload = await getCargohold(options)
  } else {
    payload = await getRealPayload(realOptions)
    if (process.env.CARGOHOLD_TARGET === 'mixed') {
      payload = alternate(
        payload,
        await getCargohold(options, { PAYLOAD_DROP_DATABASE: 'false' }),
      )
    }
  }

  await recordSchema()
  return recording ? recordCalls('payload', payload, payloadMethods) : payload
}
