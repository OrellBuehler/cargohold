export const groupBy = <T>(items: T[], key: (item: T) => string): Record<string, T[]> =>
  items.reduce<Record<string, T[]>>((groups, item) => {
    const own = key(item)
    ;(groups[own] ??= []).push(item)
    return groups
  }, {})

export const chunk = <T>(items: T[], size: number): T[][] => {
  const chunks: T[][] = []
  for (let index = 0; index < items.length; index += size) {
    chunks.push(items.slice(index, index + size))
  }
  return chunks
}

export const unique = <T>(items: T[]): T[] => [...new Set(items)]

export const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

export async function retry<T>(work: () => Promise<T>, attempts = 3, delay = 200): Promise<T> {
  let lastError: unknown
  for (let attempt = 1; attempt <= attempts; attempt++) {
    try {
      return await work()
    } catch (error) {
      lastError = error
      if (attempt < attempts) await sleep(delay * 2 ** (attempt - 1))
    }
  }
  throw lastError
}
