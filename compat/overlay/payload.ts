import type { Payload, SanitizedConfig } from 'payload'

import { BasePayload, getPayload as getRealPayload } from 'payload'

import { isRealTurn } from './mixed.ts'
import { recordSchema } from './rows.ts'
import { Server, setServer } from './server.ts'
import { sqliteClient } from './sqlite.ts'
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

const localParts = [
  'blocks',
  'collections',
  'config',
  'db',
  'decrypt',
  'destroy',
  'email',
  'encrypt',
  'encryptionKeyring',
  'getAPIURL',
  'getAdminURL',
  'globals',
  'importMap',
  'jobs',
  'kv',
  'logger',
  'secret',
  'types',
  'versions',
]

const unavailableDatabaseParts = [
  'connect',
  'createDatabase',
  'createExtensions',
  'createMigration',
  'dropDatabase',
  'generateSchema',
  'init',
  'migrate',
  'migrateDown',
  'migrateFresh',
  'migrateRefresh',
  'migrateReset',
  'migrateStatus',
]

const strict = <T extends object>(
  name: string,
  known: T,
  isAvailable: (key: string) => boolean,
): T =>
  new Proxy(known, {
    get(target, key, receiver) {
      if (typeof key === 'symbol' || !(key in target) || isAvailable(key)) {
        return Reflect.get(target, key, receiver)
      }
      throw new Error(`${name}.${key} is not available when testing Cargohold`)
    },
  })

const connectWithoutPush = async (payload: Payload, server: Server) => {
  const drop = process.env.PAYLOAD_DROP_DATABASE
  process.env.PAYLOAD_DROP_DATABASE = 'false'
  try {
    Object.assign(payload.db, { push: false })
    if (payload.db.name === 'sqlite') {
      const client = sqliteClient((method, args) => server.call('db', method, args))
      Object.assign(payload.db, { client })
    }
    if (payload.db.name === 'mongoose') {
      const { connectOptions } = payload.db as unknown as { connectOptions: object }
      Object.assign(payload.db, {
        connectOptions: { ...connectOptions, autoCreate: false, autoIndex: false },
        ensureIndexes: false,
      })
    }
    await payload.db.connect?.()
  } finally {
    process.env.PAYLOAD_DROP_DATABASE = drop
  }
}

const instances = new Map<SanitizedConfig, Payload>()

const getCargohold = async (
  { config: configOrPromise, configPath }: Options,
  environment: Record<string, string> = {},
): Promise<Payload> => {
  const config = await configOrPromise
  const running = instances.get(config)
  if (running) {
    return running
  }
  if (!configPath) {
    throw new Error('getPayload without a config file is not available when testing Cargohold')
  }

  const server = await Server.start(configPath, environment)
  setServer(config, server)

  const local = new BasePayload()
  await local.init({ config, disableDBConnect: true, disableOnInit: true })
  await connectWithoutPush(local as unknown as Payload, server)
  if (process.env.CARGOHOLD_TARGET === 'cargohold') {
    const init = () => {
      throw new Error('Payload itself is not available when testing Cargohold')
    }
    Object.assign(config, { db: { ...config.db, init } })
  }

  const remote =
    (target: 'db' | 'payload', prefix = '') =>
    (method: string) =>
    (args?: unknown) =>
      server.call(target, prefix + method, args)

  const payload = Object.assign(withMethods(local, payloadMethods, remote('payload')), {
    db: strict(
      'payload.db',
      withMethods(local.db, databaseMethods, remote('db')),
      (key) => !unavailableDatabaseParts.includes(key),
    ),
    destroy: async () => {
      instances.delete(config)
      await server.stop()
      await local.destroy()
    },
    jobs: Object.fromEntries(jobMethods.map((name) => [name, remote('payload', 'jobs.')(name)])),
    kv: {
      clear: () => server.call('payload', 'kv.clear', undefined),
      delete: (key: string) => server.call('payload', 'kv.delete', { key }),
      get: (key: string) => server.call('payload', 'kv.get', { key }),
      has: (key: string) => server.call('payload', 'kv.has', { key }),
      keys: () => server.call('payload', 'kv.keys', undefined),
      set: (key: string, value: unknown) => server.call('payload', 'kv.set', { key, value }),
    },
  })

  const standIn = strict(
    'payload',
    payload,
    (key) => payloadMethods.includes(key) || localParts.includes(key),
  ) as unknown as Payload
  server.watch(standIn)
  instances.set(config, standIn)
  return standIn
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
