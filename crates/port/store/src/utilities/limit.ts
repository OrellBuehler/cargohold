interface Entry {
  count: number
  resetTime: number
}

const store = new Map<string, Entry>()

const timer = setInterval(() => {
  const now = Date.now()
  for (const [address, entry] of store) {
    if (entry.resetTime < now) store.delete(address)
  }
}, 60_000)
timer.unref()

export function rateLimit(address: string, limit = 5, windowMs = 60_000) {
  const now = Date.now()
  const entry = store.get(address)

  if (store.size > 10_000) {
    for (const [key, value] of store.entries()) {
      if (value.resetTime < now) store.delete(key)
    }
  }

  if (!entry || now > entry.resetTime) {
    store.set(address, { count: 1, resetTime: now + windowMs })
    return { success: true, remaining: limit - 1 }
  }

  if (entry.count >= limit) {
    return { success: false, remaining: 0 }
  }

  entry.count += 1
  return { success: true, remaining: limit - entry.count }
}
