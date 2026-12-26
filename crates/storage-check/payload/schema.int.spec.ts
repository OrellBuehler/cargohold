import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, test } from 'vitest'

import { describeAdapter, describeConfig } from './describe.js'

const testDir = path.resolve(import.meta.dirname, '..')
const output = process.env.STORAGE_CHECK_OUTPUT!
const databaseName = process.env.PAYLOAD_DATABASE!.split('-')[0]

for (const file of process.env.STORAGE_CHECK_CONFIGS!.split(',')) {
  test(file, { timeout: 120_000 }, async () => {
    process.chdir(path.dirname(path.join(testDir, file)))
    const { default: exported } = await import(path.join(testDir, file))
    const config = await exported
    if (!config?.db?.init || config.db.name !== databaseName) {
      return
    }
    const collections: Record<string, any> = {}
    for (const collection of config.collections) {
      const id = collection.flattenedFields.find((field: any) => field.name === 'id')
      collections[collection.slug] = { config: collection, customIDType: id?.type }
    }
    const payload: any = {
      blocks: Object.fromEntries((config.blocks ?? []).map((block: any) => [block.slug, block])),
      collections,
      config,
      logger: { error: console.error, info: () => {}, warn: () => {} },
    }
    const adapter: any = config.db.init({ payload })
    adapter.payload = payload
    await adapter.init()
    const { generateDrizzleJson } = await adapter.requireDrizzleKit()
    mkdirSync(output, { recursive: true })
    const name = file.replace(/\.ts$/, '').replaceAll('/', '__')
    writeFileSync(
      path.join(output, `${name}.json`),
      JSON.stringify({
        adapter: describeAdapter(adapter),
        config: describeConfig(config),
        constraints: adapter.fieldConstraints,
        isChangedByHooks: adapter.afterSchemaInit.length > 0,
        snapshot: await generateDrizzleJson(adapter.schema),
        tables: adapter.rawTables,
      }),
    )
    expect(Object.keys(adapter.rawTables).length).toBeGreaterThan(0)
  })
}
