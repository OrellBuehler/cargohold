import type { Access, GlobalAfterReadHook, GlobalBeforeOperationHook, GlobalConfig, PayloadRequest } from 'payload'
import { atLeast } from '../access'

const publicOnly = new WeakSet<object>()
const reads = new WeakMap<object, number>()

const guarded = (mayEdit: Access) => {
  const isEditor = async (req: PayloadRequest, slug: string) => (await mayEdit({ req, slug })) === true
  const read: Access = async ({ req, slug }) => {
    if (!publicOnly.has(req)) return true
    return (await isEditor(req, slug as string)) || { _status: { equals: 'published' } }
  }
  const beforeOperation: GlobalBeforeOperationHook = async ({ args, global: { slug }, operation, overrideAccess, req }) => {
    const wantsDraft = operation === 'read' && !overrideAccess && Boolean(args.draft)
    if (!wantsDraft || (await isEditor(req, slug))) return args
    publicOnly.add(req)
    const published = await req.payload.db.findGlobal({ locale: req.locale ?? undefined, req, slug })
    const isEmpty = !published || Object.keys(published).length === 0
    return isEmpty ? args : { ...args, data: published }
  }
  return { beforeOperation, read }
}

const { beforeOperation, read } = guarded(atLeast('board'))

const countReads: GlobalAfterReadHook = ({ doc, req }) => {
  const count = (reads.get(req) ?? 0) + 1
  reads.set(req, count)
  return { ...doc, isPublic: publicOnly.has(req), reads: count }
}

export const Notice: GlobalConfig = {
  slug: 'notice',
  access: { read, update: atLeast('board') },
  fields: [
    { name: 'title', type: 'text', localized: true },
    { name: 'text', type: 'textarea' },
  ],
  hooks: { afterRead: [countReads], beforeOperation: [beforeOperation] },
  versions: { drafts: true },
}
