import path from 'node:path'

const isBinary = new Set(['files.create', 'quotes.pdf'])

export async function stripeMethods(payloadDir: string): Promise<Record<string, string>> {
  const file = Bun.resolveSync('stripe', path.join(payloadDir, 'packages/plugin-stripe/src'))
  const { default: Stripe } = await import(file)

  let request = ''
  const getClientName = () => 'none'
  const makeRequest = async (host: string, _port: string, address: string, method: string) => {
    const place = host === 'api.stripe.com' ? '' : `https://${host}`
    request = `${method} ${place}${decodeURIComponent(address.split('?')[0])}`
    return {
      getHeaders: () => ({}),
      getStatusCode: () => 200,
      getRawResponse: () => ({}),
      toJSON: async () => ({}),
      toStream: () => ({}),
    }
  }
  const stripe = new Stripe('key', { apiVersion: '2022-08-01', httpClient: { getClientName, makeRequest } })

  const methods: Record<string, string> = {}
  const visit = async (resource: any, name: string) => {
    for (const key in resource) {
      const value = resource[key]
      if (key.startsWith('_') || key === 'constructor' || !value) {
        continue
      }
      const own = name ? `${name}.${key}` : key
      if (typeof value === 'object') {
        if (value._stripe || Object.getPrototypeOf(value)?.constructor?.name === 'ResourceNamespace') {
          await visit(value, own)
        }
      } else if (typeof value === 'function' && name) {
        const args: string[] = []
        while (args.length < 5) {
          request = ''
          try {
            await resource[key](...args)
          } catch (error: any) {
            const param = /Argument "(\w+)" must be a string/.exec(error.message)?.[1]
            if (param) {
              args.push(`{${param}}`)
              continue
            }
          }
          break
        }
        if (request && !isBinary.has(own)) {
          methods[own] = request
        }
      }
    }
  }
  await visit(stripe, '')
  return Object.fromEntries(Object.entries(methods).sort(([a], [b]) => (a < b ? -1 : 1)))
}
