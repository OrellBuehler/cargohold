import type { AfterScheduleFn, TaskConfig, WorkflowConfig } from 'payload'
import { chunk, groupBy, sleep } from '../lib/list'

const tracked =
  (next?: AfterScheduleFn): AfterScheduleFn =>
  async (args) => {
    const { job, queueable, req, status } = args
    await req.payload.create({
      collection: 'audit-log',
      data: {
        action: `schedule ${status}`,
        changes: [{ field: queueable.taskConfig?.slug, to: Boolean(job) }],
        slug: 'jobs',
      },
      overrideAccess: true,
    })
    return (next ?? args.defaultAfterSchedule)?.(args)
  }

export const remindMembers: TaskConfig<'remindMembers'> = {
  handler: async ({ input, req }) => {
    const days = input.days ?? 14
    const until = new Date()
    until.setDate(until.getDate() + days)
    let page = 1
    let sent = 0
    let hasNextPage = true
    while (hasNextPage) {
      const result = await req.payload.find({
        collection: 'users',
        limit: 100,
        page,
        where: {
          memberUntil: { less_than_equal: until.toISOString() },
          reminded: { not_equals: true },
        },
        overrideAccess: true,
      })
      for (const group of chunk(result.docs, 10)) {
        await Promise.all(
          group.map((user) =>
            req.payload.sendEmail({
              subject: 'Your membership ends soon',
              text: `Dear ${user.name}, your membership ends on ${new Date(user.memberUntil!).toLocaleDateString('de-CH')}.`,
              to: user.email,
            }),
          ),
        )
        sent += group.length
        await sleep(1000)
      }
      hasNextPage = result.hasNextPage
      page = result.nextPage ?? page + 1
    }
    return { output: { sent } }
  },
  inputSchema: [{ name: 'days', type: 'number' }],
  outputSchema: [{ name: 'sent', type: 'number' }],
  retries: 2,
  schedule: [{ cron: '0 6 * * *', hooks: { afterSchedule: tracked() }, queue: 'nightly' }],
  slug: 'remindMembers',
}

export const cleanUp: TaskConfig<'cleanUp'> = {
  handler: async ({ req }) => {
    const old = new Date(Date.now() - 1000 * 60 * 60 * 24 * 365).toISOString()
    const { docs, errors } = await req.payload.delete({
      collection: 'audit-log',
      where: { createdAt: { less_than: old } },
      overrideAccess: true,
    })
    if (errors.length) {
      throw new Error(errors.map((error) => error.message).join('; '))
    }
    return { output: { deleted: docs.length } }
  },
  outputSchema: [{ name: 'deleted', type: 'number' }],
  slug: 'cleanUp',
}

export const noteGood: TaskConfig<'noteGood'> = {
  handler: async ({ input, req }) => {
    const { totalDocs } = await req.payload.count({
      collection: 'goods',
      overrideAccess: true,
      where: { name: { equals: input.name } },
    })
    await req.payload.create({
      collection: 'audit-log',
      data: { action: 'noted', changes: [{ found: totalDocs }], document: input.name, slug: 'goods' },
      overrideAccess: true,
      req,
    })
    return { output: {} }
  },
  inputSchema: [{ name: 'name', type: 'text', required: true }],
  slug: 'noteGood',
}

export const report: WorkflowConfig<'report'> = {
  handler: async ({ job, req, tasks }) => {
    const { deleted } = await tasks.cleanUp('clean', { input: {} })
    const { docs } = await req.payload.find({ collection: 'users', pagination: false, overrideAccess: true })
    const byRank = groupBy(docs, (user) => user.rank ?? 'guest')
    const lines = Object.entries(byRank).map(([rank, users]) => `${rank}: ${users.length}`)
    await req.payload.sendEmail({
      subject: `Report ${job.id}`,
      text: [`Deleted entries: ${deleted}`, ...lines].join('\n'),
      to: job.input.to,
    })
  },
  inputSchema: [{ name: 'to', type: 'email', required: true }],
  slug: 'report',
}
