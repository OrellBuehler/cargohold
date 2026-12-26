import type {
  CollectionAfterChangeHook,
  CollectionAfterLoginHook,
  CollectionAfterReadHook,
  CollectionBeforeChangeHook,
  CollectionBeforeValidateHook,
  FieldHook,
} from 'payload'
import { ValidationError } from 'payload'
import { gravatar, newToken } from '../lib/tokens'
import { retry } from '../lib/list'

const greetings = {
  de: { subject: 'Willkommen im Club', text: (name: string) => `Hallo ${name}, schön bist du da!` },
  en: { subject: 'Welcome to the club', text: (name: string) => `Hi ${name}, great to have you!` },
}

export const welcome: CollectionAfterChangeHook = async ({ doc, operation, req }) => {
  if (operation !== 'create') return doc
  const locale = doc.language === 'en' ? 'en' : 'de'
  const { subject, text } = greetings[locale]
  try {
    await req.payload.sendEmail({
      html: `<p>${text(doc.name)}</p>`,
      subject,
      to: doc.email,
    })
  } catch (error) {
    req.payload.logger.error({ err: error, msg: `Could not greet ${doc.email}` })
  }
  return doc
}

export const memberNumber: CollectionBeforeChangeHook = async ({ data, operation, req }) => {
  if (operation !== 'create' || data.number) return data
  const { docs } = await req.payload.find({
    collection: 'users',
    limit: 1,
    req,
    sort: '-number',
    overrideAccess: true,
  })
  const last = Number.parseInt(docs[0]?.number?.replace(/\D/g, '') || '0', 10)
  data.number = `M-${String(last + 1).padStart(5, '0')}`
  data.calendarToken ??= newToken()
  return data
}

export const locate: CollectionBeforeChangeHook = async ({ data, originalDoc, req }) => {
  const isSame = (['street', 'zip', 'city'] as const).every(
    (key) => data.address?.[key] === originalDoc?.address?.[key],
  )
  if (isSame || !data.address?.city) return data
  const query = new URLSearchParams({
    format: 'json',
    limit: '1',
    q: [data.address.street, `${data.address.zip ?? ''} ${data.address.city}`.trim()]
      .filter(Boolean)
      .join(', '),
  })
  try {
    const [place] = await retry(async () => {
      const response = await fetch(`https://nominatim.openstreetmap.org/search?${query}`, {
        headers: { 'User-Agent': 'club' },
        signal: AbortSignal.timeout(3000),
      })
      if (!response.ok) throw new Error(`Status ${response.status}`)
      return (await response.json()) as { lat: string; lon: string }[]
    })
    if (place) data.location = [Number(place.lon), Number(place.lat)]
  } catch (error) {
    req.payload.logger.warn(`No place for ${data.address.city}: ${(error as Error).message}`)
  }
  return data
}

export const oneEmail: CollectionBeforeValidateHook = async ({ data, originalDoc, req }) => {
  if (!data?.email) return data
  const email = data.email.trim().toLowerCase()
  const { docs } = await req.payload.find({
    collection: 'users',
    depth: 0,
    limit: 1,
    req,
    where: {
      and: [
        { 'otherEmails.email': { equals: email } },
        ...(originalDoc?.id ? [{ id: { not_equals: originalDoc.id } }] : []),
      ],
    },
    overrideAccess: true,
  })
  if (docs.length) {
    throw new ValidationError(
      { collection: 'users', errors: [{ message: req.t('error:userEmailAlreadyRegistered'), path: 'email' }] },
      req.t,
    )
  }
  return { ...data, email }
}

export const avatar: FieldHook = ({ data, siblingData, value }) =>
  value || gravatar(siblingData?.email ?? data?.email ?? '')

export const fullName: FieldHook = ({ siblingData }) =>
  [siblingData.firstName, siblingData.lastName].filter(Boolean).join(' ') || null

export const age: FieldHook = ({ siblingData: { birthday } }) => {
  if (!birthday) return undefined
  const born = new Date(birthday)
  const today = new Date()
  let years = today.getFullYear() - born.getFullYear()
  const month = today.getMonth() - born.getMonth()
  if (month < 0 || (month === 0 && today.getDate() < born.getDate())) years--
  return years
}

export const hideForOthers: CollectionAfterReadHook = ({ doc, req }) => {
  if (req.user?.id === doc.id || req.payloadAPI === 'local') return doc
  const { phone, birthday, address, ...visible } = doc
  return { ...visible, address: address?.city ? { city: address.city } : undefined }
}

export const rememberLogin: CollectionAfterLoginHook = async ({ req, user }) => {
  const agent = req.headers.get('user-agent') || 'unknown'
  const logins = [{ agent, at: new Date().toISOString() }, ...(user.logins || [])].slice(0, 10)
  await req.payload.update({
    id: user.id,
    collection: 'users',
    context: { skipAudit: true },
    data: { lastLogin: logins[0]?.at, logins },
    req,
    overrideAccess: true,
  })
  return user
}
