import { z } from 'zod'

export const requestSchema = z.object({
  email: z.string().email('Please enter a valid email'),
  message: z.string().trim().min(10, 'Message is too short').max(1000),
  name: z.string().trim().min(1, 'Name is required'),
  phone: z.string().regex(/^\+?[0-9 ]{6,20}$/, 'Wrong number').optional().or(z.literal('')),
  topic: z.enum(['rooms', 'prices', 'other']).default('other'),
})
export type Request = z.infer<typeof requestSchema>

export const staySchema = z
  .object({
    from: z.coerce.date(),
    guests: z.coerce.number().int().min(1).max(12),
    notes: z.string().max(20).nullish(),
    to: z.coerce.date(),
  })
  .refine((stay) => stay.to > stay.from, { message: 'Ends before it starts', path: ['to'] })

export const codeSchema = z
  .object({ code: z.string().min(4), repeat: z.string() })
  .superRefine((value, ctx) => {
    if (value.code !== value.repeat) {
      ctx.addIssue({ code: z.ZodIssueCode.custom, message: 'Not the same', path: ['repeat'] })
    }
    if (/^\d+$/.test(value.code)) {
      ctx.addIssue({ code: z.ZodIssueCode.custom, message: 'Only digits', path: ['code'] })
    }
  })

type Item = { items?: Item[]; label: string }

export const itemSchema: z.ZodType<Item> = z.object({
  items: z.lazy(() => itemSchema.array().max(2)).optional(),
  label: z.string().min(1),
})

export const searchSchema = z.object({
  limit: z.coerce.number().int().min(1).max(50).optional(),
  page: z.coerce.number().int().positive().optional(),
  q: z.string().trim().default(''),
  sort: z.enum(['name', '-name']).optional().catch(undefined),
})
