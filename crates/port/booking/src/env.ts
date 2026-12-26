import { z } from 'zod'

const schema = z.object({
  DATABASE_URL: z.string().min(1).default('file:./app.db'),
  MAX_GUESTS: z.coerce.number().int().positive().default(4),
  PAYLOAD_SECRET: z.string().min(8).default('secret-of-the-booking-app'),
  SUPPORT_EMAIL: z.string().email().optional(),
  TOPICS: z
    .string()
    .default('rooms, prices')
    .transform((value) => value.split(',').map((topic) => topic.trim())),
})

const parsed = schema.safeParse(process.env)
if (!parsed.success) {
  console.error('Wrong settings', parsed.error.flatten().fieldErrors)
  throw new Error('Wrong settings')
}

export const env = parsed.data
