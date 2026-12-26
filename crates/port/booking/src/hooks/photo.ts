import { APIError } from 'payload'
import type { CollectionAfterOperationHook, CollectionBeforeOperationHook } from 'payload'

export const namePhoto: CollectionBeforeOperationHook = ({ operation, req }) => {
  if ((operation !== 'create' && operation !== 'update') || !req.file) return
  const original = req.file.name
  const extension = original.split('.').pop()
  const base = original.slice(0, original.lastIndexOf('.')).toLowerCase()
  req.file.name = `${base.replace(/[^a-z0-9]+/g, '-')}.${extension}`
  req.context.originalName = original
}

export const describePhoto: CollectionBeforeOperationHook = ({ args, operation, req }) => {
  if (operation === 'create') {
    return {
      ...args,
      data: { alt: req.file?.name, ...args.data, originalName: req.context.originalName },
    }
  }
  if (operation === 'updateByID' || operation === 'update') {
    args.data.changes = [...(args.data.changes ?? []), { by: req.user?.name, size: req.file?.size }]
    if (args.data.alt === '') delete args.data.alt
  }
  return args
}

export const writeNote: CollectionBeforeOperationHook = ({ args, operation, req }) => {
  if (operation !== 'create' || !args.data.note) return args
  const data = Buffer.from(`Note: ${args.data.note}`, 'utf-8')
  req.file = { data, mimetype: 'text/plain', name: 'note.txt', size: data.length }
  return args
}

export const showPhotos: CollectionAfterOperationHook = async ({ args, operation, req, result }) => {
  if (operation === 'create') {
    await req.payload.sendEmail({ subject: `Photo ${result.filename}`, to: 'photos@rooms.test' })
    result.isNew = true
  }
  if (operation === 'find') {
    for (const doc of result.docs) doc.label = `${doc.alt ?? '-'} (${result.totalDocs})`
    result.docs = result.docs.filter((doc: any) => !doc.hidden)
  }
  if (operation === 'findByID') return { ...result, label: `${result.alt} by ${args.req.user?.name}` }
  return result
}

export const checkLogin: CollectionBeforeOperationHook = ({ args, operation }) => {
  if (operation !== 'login') return
  const { data } = args
  if (data.email?.endsWith('@spam.test')) throw new APIError('Not welcome', 403)
  data.email = data.email?.replace(/^mailto:/, '')
}
