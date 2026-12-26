import type { TaskConfig, WorkflowConfig } from 'payload'

export const remind: TaskConfig<any> = {
  slug: 'remind',
  retries: 2,
  schedule: [{ cron: '0 8 * * *', queue: 'daily' }],
  inputSchema: [{ name: 'days', type: 'number' }],
  outputSchema: [{ name: 'sent', type: 'number' }],
  handler: async ({ input, req }) => {
    const limit = new Date()
    limit.setDate(limit.getDate() - (input.days ?? 7))
    let sent = 0
    let page = 1
    let hasNextPage = true
    while (hasNextPage) {
      const result = await req.payload.find({
        collection: 'orders',
        page,
        limit: 100,
        where: { status: { equals: 'open' }, createdAt: { less_than: limit.toISOString() } },
        overrideAccess: true,
      })
      for (const order of result.docs) {
        await req.payload.sendEmail({
          to: order.email,
          subject: 'Reminder',
          text: `Order ${order.number} is still open`,
        })
        sent++
      }
      hasNextPage = result.hasNextPage
      page++
    }
    req.payload.logger.info(`${sent} reminders sent`)
    return { output: { sent } }
  },
}
