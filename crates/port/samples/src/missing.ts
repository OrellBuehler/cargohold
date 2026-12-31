import type { CollectionBeforeChangeHook } from 'payload'

const isDefined = (value) => value !== undefined
const noteOf = (item) => (item.price > 1 ? item.name : undefined)
const slugOf = (item) => {
  if (item.price > 1) return item.name
}
const hasOwn = (list, own) => list?.includes(own)
const isOpenTo = (list, own) => {
  if (own === 'all') return true
  return list?.includes(own)
}
const later = async (item) => {
  await Promise.resolve()
  if (item.price > 1) return item.name
}

export const missing: CollectionBeforeChangeHook[] = [
  ({ data }) => ({
    known: [data.vat, data.missing, null, data.name].filter((own) => own !== undefined),
    named: [data.vat, data.missing, null].filter(isDefined),
    typed: [data.vat, data.missing, null].filter((own) => typeof own !== 'undefined'),
    both: [data.vat, data.missing, null].filter((own) => own !== undefined && own !== null),
  }),
  ({ data }) => ({
    notes: data.items.map(noteOf).filter(isDefined),
    slugs: data.items.map(slugOf).filter((own) => own !== undefined),
    counts: data.items.map((item) => item.quantity).filter((own) => own !== undefined).length,
  }),
  ({ data }) => {
    const names = data.items
      .map((item, at) => {
        switch (item.id) {
          case 1:
            return `${at} one`
          case 2:
            return undefined
          default:
            return null
        }
      })
      .filter((own) => own !== undefined)
    return { names, count: names.length }
  },
  async ({ data }) => {
    const names = (await Promise.all(data.items.map(later))).filter(isDefined)
    const notes = (
      await Promise.all(
        data.items.map(async (item) => {
          const own = await later(item)
          return own === undefined ? undefined : { own }
        }),
      )
    ).filter((own) => own !== undefined)
    return { names, notes }
  },
  ({ data }) => {
    const notes = Object.fromEntries(data.items.map((item) => [item.name, item.missing]))
    const own = Object.fromEntries([
      ['name', data.name],
      ['missing', data.missing],
      ['nothing', null],
    ])
    const isMissing = [notes.a === undefined, own.missing === undefined, own.nothing === undefined]
    return { isMissing, notes, own }
  },
  ({ data }) => {
    const notes = new Map(data.items.map((item) => [item.name, item.missing]))
    let unknown = 0
    for (const [name, note] of notes) {
      if (note === undefined) unknown += name.length
    }
    return {
      isMissing: notes.get('a') === undefined,
      has: notes.has('a'),
      names: [...notes.keys()],
      notes: [...notes.values()],
      unknown,
    }
  },
  ({ data }) => {
    const known = new Map()
    let calls = 0
    const noteFor = (item) => {
      const own = known.get(item.name)
      if (own !== undefined) return own
      calls += 1
      const note = item.price > 1 ? item.name : item.missing
      known.set(item.name, note)
      return note
    }
    const notes = [...data.items, ...data.items].map((item) => noteFor(item) ?? 'none')
    return { notes, calls, size: known.size }
  },
  ({ data }) => {
    const changes = { name: data.missing, vat: 5 }
    const defaults = { size: 1, vat: 2, name: 'none' }
    return {
      data: { ...data, ...changes },
      own: { ...defaults, ...{ size: data.missing, more: true } },
      copy: Object.assign({}, defaults, changes),
    }
  },
  ({ data }) => {
    const [first = 'none', , third = 'none'] = ['a', data.missing, 'c']
    const [tag = 'none'] = data.tags
    const [, rest = 'none'] = data.name.split('-')
    const load = () => [data.name, null]
    const [name, error] = load()
    return { first, third, tag, rest, name, isFine: error === null }
  },
  ({ data }) => ({
    none: data.missing?.includes('x'),
    some: data.tags?.includes('x'),
    certain: data.missing?.startsWith('x') ?? 'unknown',
    isNo: data.missing?.startsWith('x') === false,
    any: data.missing?.some((own) => own === 'x') ?? 'unknown',
    or: data.missing?.includes('x') || null,
    deep: data.missing?.tags.includes('x'),
    last: data.items[99]?.name.startsWith('a'),
  }),
  ({ data }) => {
    const isEvery = data.missing?.every((own) => own === 'x')
    if (data.missing?.includes('x')) return { a: 1 }
    return { isEvery: isEvery ?? 'unknown', isMissing: isEvery === undefined, isNot: !isEvery }
  },
  ({ data }) => {
    const isEither = data.tags?.includes('zz') || data.missing?.includes('x')
    const isBoth = data.missing?.includes('x') && data.tags?.includes('x')
    return {
      isEither: isEither ?? 'unknown',
      isBoth: isBoth ?? 'unknown',
      isNamed: data.missing?.includes('x') || data.name === 'x',
      isOther: !data.missing?.includes('x') && data.tags?.includes('x'),
      ...(!data.missing?.includes('x') && { more: 1 }),
      ...(data.missing?.includes('x') && { less: 1 }),
    }
  },
  ({ data }) => ({
    none: hasOwn(data.missing, 'x') ?? 'unknown',
    isSame: hasOwn(data.missing, 'x') === hasOwn(data.tags, 'zz'),
    chosen: hasOwn(data.missing, 'x') ? 1 : 2,
    all: isOpenTo(data.missing, 'all'),
    open: isOpenTo(data.missing, 'x') ?? 'unknown',
    kept: data.items.filter((item) => hasOwn(data.missing, item.name)).length,
    flags: data.items.map((item) => hasOwn(data.missing, item.name) ?? 'unknown'),
  }),
]
