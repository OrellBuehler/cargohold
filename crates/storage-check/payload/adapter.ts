import type { ChildProcessWithoutNullStreams } from 'node:child_process'

import * as payloadPostgres from '@payloadcms/db-postgres'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { appendFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { setImmediate } from 'node:timers/promises'
import { setFlagsFromString } from 'node:v8'
import { runInNewContext } from 'node:vm'
import { ValidationError } from 'payload'
import { getNestedRelationshipReadConstraint } from 'payload/internal'

import { errorFromWire } from '../__cargohold/errors.js'
import { sqliteClient } from '../__cargohold/sqlite.js'
import { describeAdapter, describeConfig } from './describe.js'

export * from '@payloadcms/db-postgres'

const methods = [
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
  'findDocumentLocks',
  'findGlobal',
  'findGlobalVersions',
  'findOne',
  'findVersions',
  'queryDrafts',
  'updateGlobal',
  'updateGlobalVersion',
  'updateJobs',
  'updateMany',
  'updateOne',
  'updateVersion',
  'upsert',
]

setFlagsFromString('--expose_gc')
const collectGarbage = runInNewContext('gc')

const stopped = { error: { name: 'Error', message: 'The storage process stopped' } }

const withoutUndefined = (value: any): any => {
  if (value === undefined) {
    return null
  }
  if (Array.isArray(value)) {
    return value.map(withoutUndefined)
  }
  return value && Object.getPrototypeOf(value) === Object.prototype
    ? Object.fromEntries(Object.entries(value).map(([key, item]) => [key, withoutUndefined(item)]))
    : value
}

// Payload keeps the read access of related documents under a symbol, which JSON leaves out
const withReadable = (where: any): any => {
  if (Array.isArray(where)) {
    return where.map(withReadable)
  }
  if (!where || Object.getPrototypeOf(where) !== Object.prototype) {
    return where
  }
  const entries = Object.entries(where).map(([key, value]) => [key, withReadable(value)])
  const readable = getNestedRelationshipReadConstraint(where)
  return Object.fromEntries(readable ? [...entries, ['$readable', readable]] : entries)
}

class Storage {
  private readonly child: ChildProcessWithoutNullStreams
  private readonly waiting = new Map<number, (answer: any) => void>()
  private hasStopped = false
  private next = 0

  constructor(url: string, adapter: any) {
    this.child = spawn(process.env.STORAGE_CHECK_PROGRAM!, ['serve'], {
      env: { ...process.env, DATABASE_URL: url },
    })
    createInterface({ input: this.child.stdout }).on('line', (line) => {
      const { id, ...answer } = JSON.parse(line)
      this.waiting.get(id)?.(answer)
      this.waiting.delete(id)
    })
    this.child.stderr.on('data', (data) => process.stderr.write(data))
    this.child.on('exit', () => {
      this.hasStopped = true
      for (const answer of this.waiting.values()) {
        answer(stopped)
      }
    })
    this.child.stdin.on('error', () => {})
    this.write({
      adapter: describeAdapter(adapter),
      config: describeConfig(adapter.payload.config),
    })
  }

  private write(line: unknown) {
    this.child.stdin.write(JSON.stringify(line) + '\n')
  }

  async call(method: string, { req, ...args }: any = {}) {
    const transaction = await (args.transaction ?? req?.transactionID)
    const id = this.next++
    for (const [key, value] of Object.entries(args)) {
      if (value === null) {
        delete args[key]
      }
    }
    if (args.where) {
      args.where = withoutUndefined(method === 'find' ? withReadable(args.where) : args.where)
    }
    if (args.joins) {
      args.joins = Object.fromEntries(
        Object.entries<any>(args.joins).map(([path, join]) => [
          path,
          join?.where ? { ...join, where: withoutUndefined(join.where) } : join,
        ]),
      )
    }
    const answer = await new Promise<any>((resolve) => {
      if (this.hasStopped) {
        return resolve(stopped)
      }
      this.waiting.set(id, resolve)
      this.write({ id, args, method, transaction })
    })
    if (process.env.STORAGE_CHECK_LOG) {
      appendFileSync(
        process.env.STORAGE_CHECK_LOG,
        JSON.stringify({ args, method, transaction, ...answer }) + '\n',
      )
    }
    if (!answer.error) {
      return answer.result
    }
    const error: any = errorFromWire(answer.error)
    if (answer.isWriteConflict) {
      error.codeName = 'WriteConflict'
    }
    if (error instanceof ValidationError && answer.error.data) {
      const { collection, errors, global, id } = answer.error.data
      throw new ValidationError(
        {
          id,
          collection,
          errors: errors.map((one: any) => ({
            ...one,
            message: req?.t ? req.t('error:valueMustBeUnique') : one.message,
          })),
          global,
        } as any,
        req?.t,
      )
    }
    throw error
  }

  async stop() {
    this.child.stdin.end()
    if (!this.hasStopped) {
      await once(this.child, 'exit')
    }
  }
}

const freeFiles = async () => {
  // A file stays locked until the statements of its closed client are collected
  await setImmediate()
  collectGarbage()
}

export const onStorage = (
  build: (url: string) => any,
  url: string,
  hasTransactions: boolean,
): any => {
  const outer = build(url)
  const isFile = outer.name === 'sqlite'
  return {
    ...outer,
    freeFiles,
    fromPayload: build,
    on: (other: string) => onStorage(build, other, hasTransactions),
    init({ payload }: any) {
      const adapter = outer.init({ payload })
      const { connect, destroy } = adapter
      let storage: Promise<Storage | undefined> = Promise.resolve(undefined)
      let settings = ''
      const stop = async () => (await storage)?.stop()
      const start = () => {
        const stopping = stop()
        settings = JSON.stringify(describeAdapter(adapter))
        storage = stopping.then(() => new Storage(url, adapter))
      }
      const call = async (method: string, parameters?: any) => {
        if (settings !== JSON.stringify(describeAdapter(adapter))) {
          start()
        }
        return (await storage)!.call(method, parameters)
      }

      adapter.connect = async function (...parameters: any[]) {
        if (isFile) {
          await stop()
          adapter.client = undefined
        }
        if (outer.name === 'mongoose') {
          adapter.ensureIndexes = false
          adapter.connectOptions = { ...adapter.connectOptions, autoIndex: false }
        }
        await connect.apply(this, parameters)
        if (isFile) {
          adapter.client.close()
          Object.assign(adapter.client, sqliteClient(call))
          await freeFiles()
        }
        start()
      }
      adapter.pushSchema = () => call('pushSchema')
      adapter.destroy = async function (...parameters: any[]) {
        await stop()
        await destroy?.apply(this, parameters)
      }
      for (const method of methods) {
        adapter[method] = async (parameters: any) => {
          if (method === 'create') {
            // Payload's storage changes the caller's object too, and a test relies on it
            parameters.data.createdAt ||= new Date().toISOString()
          }
          const isGlobal = method === 'deleteVersions' && parameters.globalSlug
          const name = isGlobal ? 'deleteGlobalVersions' : method
          const result = await call(name, parameters)
          return method === 'deleteVersions' ? [] : result
        }
      }
      if (hasTransactions) {
        adapter.beginTransaction = async () => call('beginTransaction')
        adapter.commitTransaction = async (transaction: any) =>
          call('commitTransaction', { transaction })
        adapter.rollbackTransaction = async (transaction: any) =>
          call('rollbackTransaction', { transaction })
      }
      return adapter
    },
  }
}

export const postgresAdapter = (args: any) =>
  onStorage(
    (connectionString) =>
      payloadPostgres.postgresAdapter({ ...args, pool: { ...args.pool, connectionString } }),
    args.pool.connectionString,
    args.transactionOptions !== false,
  )
