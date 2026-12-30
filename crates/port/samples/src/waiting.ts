import type { CollectionBeforeChangeHook } from 'payload'

const loaded = new Map<string, { at: number; uses: number }>()
const pending = new Set<string>()
let line: string[] = []
let isRunning = false
let runs = 0
let first: string | undefined
let steps = ''

const pause = (time = 1) => new Promise((resolve) => setTimeout(resolve, time))

const load = async (name: string) => {
  const found = loaded.get(name)
  if (found) {
    found.uses++
    return `${name} ${found.uses}`
  }
  await pause()
  loaded.set(name, { at: loaded.size, uses: 1 })
  return `new ${name}`
}

const nameOf = async (name: string) => {
  runs++
  await pause()
  return name.trim().toLowerCase()
}

const run = async (names: string[]) => {
  if (isRunning) throw new Error('Runs already')
  isRunning = true
  try {
    for (const name of names) {
      await pause()
      if (name === 'z') throw new Error('Not z')
      line.push(name)
    }
    return line.length
  } finally {
    isRunning = false
  }
}

const noted: string[] = []

const note = (text: string) => {
  noted.push(text)
}

const noteLater = async (text: string) => {
  await pause()
  noted.push(text)
  return noted.length
}

const made = async (name: string) => {
  await noteLater(name)
  return { name, kind: 'made' }
}

const greet = (name: string, _count?: number) => {
  if (!name) return 'Nobody'
  return `Hello ${name}`
}

const titleOf = ({ name, kind }) => {
  if (!name) return kind
  return `${name}, ${kind}`
}

const chosen = (isWanted: boolean, count: number) => {
  note('chosen')
  if (isWanted) return count
  return null
}

export const waiting: CollectionBeforeChangeHook[] = [
  async ({ data }) => {
    const names = []
    for (const { name } of data.items) names.push(await load(name))
    return { names, size: loaded.size }
  },
  async ({ data }) => {
    first ??= await nameOf(data.name)
    const own = first || (await nameOf('None'))
    return { first, own, runs }
  },
  async ({ data }) => {
    let error: string | null = null
    let count = 0
    try {
      count = await run(data.tags)
    } catch (failure) {
      error = (failure as Error).message
    }
    return { count, error, isRunning, line }
  },
  async ({ data }) => {
    const done: string[] = []
    while (line.length > 1) {
      const name = line.shift()
      await pause()
      done.push(name)
      if (done.length > 3) break
    }
    return { done, left: line.length, name: data.name }
  },
  async ({ data }) => {
    for (const { name } of data.items) pending.add(name)
    const all: string[] = []
    for (const name of pending) {
      await pause()
      all.push(await nameOf(name))
      pending.delete(name)
    }
    return { all, left: pending.size, runs }
  },
  async ({ data }) => {
    if (!isRunning) {
      isRunning = true
      steps += 'a'
      await pause()
      steps += 'b'
      isRunning = false
    } else if (data.name) {
      steps += 'c'
    }
    if (steps.length > 4) {
      const all = steps
      steps = ''
      await pause()
      return { all, steps }
    }
    return { steps }
  },
  async ({ data }) => {
    const last = [...loaded.keys()].at(-1)
    if (data.name) {
      await pause()
      loaded.delete(last)
    } else {
      loaded.clear()
    }
    return { last, size: loaded.size, all: [...loaded.entries()].map(([name, { uses }]) => `${name}${uses}`) }
  },
  async ({ data }) => {
    try {
      runs = data.items.length
      if (data.name === 'x') return { runs, isEarly: true }
      await pause()
      if (runs > 2) throw new Error(`${runs} are too many`)
    } catch (error) {
      runs = 100
      return { runs, error: (error as Error).message }
    } finally {
      runs++
    }
    return { runs }
  },
  ({ data }) => {
    try {
      if (data.tags.length === 0) return data
      data.first = JSON.parse(data.tags[0])
    } catch {
      data.first = null
    }
    data.isRead = true
    return data
  },
  ({ data }) => {
    try {
      data.value = JSON.parse(data.name)
      return data
    } catch {
      data.isWrong = true
      return data
    } finally {
      runs = data.tags.length
    }
  },
  async ({ data }) => {
    const names: string[] = []
    try {
      for (const { name } of data.items) {
        if (name === 'a') return { names, isEarly: true }
        await pause()
        names.push(name)
      }
      if (names.length > 1) return { names }
    } finally {
      runs += names.length
    }
    return { all: names, runs }
  },
  async ({ data }) => {
    const first = note('first')
    const second = await noteLater('second')
    const [third] = await Promise.all([noteLater('third'), noteLater('fourth')])
    const greeting = greet(data.name, await noteLater('fifth'))
    const title = titleOf(await made('sixth'))
    const nothing = chosen(false, await noteLater('seventh'))
    const missing = note('eighth') ?? 'missing'
    return { third, greeting, title, nothing, missing, notes: noted.join(' ') }
  },
]
