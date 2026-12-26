import { compare, emails, finish, hide, login, step } from '../check/compare.ts'

const calls: Record<string, string[]> = {}
Bun.serve({
  async fetch(request) {
    const { pathname } = new URL(request.url)
    const from = request.headers.get('user-agent')?.startsWith('node') ? 'payload' : 'cargohold'
    ;(calls[from] ??= []).push(`${request.method} ${pathname} ${request.headers.get('authorization')} ${await request.text()}`)
    if (pathname === '/token') return Response.json({ access_token: 'secret', expires_in: 3600 })
    if (pathname === '/rates/XXX') return new Response('not found', { status: 404 })
    return Response.json({ value: pathname.length / 10 })
  },
  port: 4103,
})

hide('from', (from) => (from > '2099' ? from : typeof from))

const ask = (path: string, as?: string) => step(path, { as, path })
const post = (name: string, path: string, body?: object, as = 'admin', id?: string) =>
  step(name, { as, body, id, method: 'POST', path })
const change = (name: string, path: string, body: object, as = 'admin') => step(name, { as, body, method: 'PATCH', path })

await step('login admin', { body: { email: 'admin@example.com', password: 'change-me' }, method: 'POST', path: '/users/login' }, (answer, { ids, sessions }) => {
  sessions.admin = answer.token
  ids.admin = answer.user?.id
})
await post('user without the right role', '/users', { email: 'eva@shop.test', password: 'test1234' })
await change('admin gets all roles', '/users/<admin>', { firstName: 'Ada', lastName: 'Byron', roles: ['admin'] })
for (const [name, data] of Object.entries({ eva: { firstName: 'Eva', role: 'editor' }, uma: { lastName: 'Umber' } })) {
  await post(`create ${name}`, '/users', { email: `${name}@shop.test`, password: 'test1234', ...data }, 'admin', name)
  await login(name, `${name}@shop.test`)
}
await change('role by oneself', '/users/<uma>', { firstName: 'Uma', role: 'admin' }, 'uma')
await change('another user', '/users/<eva>', { firstName: 'Uma' }, 'uma')
await ask('/users?sort=email', 'uma')
await ask('/users?sort=-email', 'admin')

const manual = {
  root: {
    type: 'root',
    children: [
      { type: 'heading', children: [{ type: 'text', text: 'Use', version: 1 }], tag: 'h2', version: 1 },
      { type: 'paragraph', children: [{ type: 'text', format: 1, text: 'Pour <coffee>', version: 1 }], version: 1 },
    ],
    direction: 'ltr',
    format: '',
    indent: 0,
    version: 1,
  },
}
const products: [string, object, string?][] = [
  ['cup', { _status: 'published', manual, price: 12.5, stock: 5, title: 'Größe Tasse für Öl' }],
  ['pot', { _status: 'published', price: 40, publishedAt: '2099-01-01T00:00:00.000Z', slug: ' My POT ', stock: 1, title: 'Pot' }],
  ['gift', { _status: 'published', isFree: true, stock: 100, title: 'Gift' }],
  ['draft', { _status: 'draft', price: 1, title: 'Draft' }],
  ['without price', { _status: 'published', title: 'No price' }],
  ['negative', { _status: 'published', price: -1, title: 'Negative' }],
  ['without title', { _status: 'published', price: 1 }],
  ['by a user', { price: 1, title: 'No' }, 'uma'],
]
for (const [name, data, as] of products) await post(`product ${name}`, '/products', data, as ?? 'eva', name)
await change('related', '/products/<pot>', { related: ['<cup>', '<gift>'] }, 'eva')
await change('related to itself', '/products/<pot>', { related: ['<pot>'] }, 'eva')
await change('without slug', '/products/<cup>', { slug: '', title: 'Tasse' }, 'eva')
await ask('/products?sort=title')
await ask('/products?sort=title&limit=2&page=2', 'uma')
await ask('/products/<pot>')
await ask('/products/<pot>?depth=1', 'eva')
await ask('/products/versions?sort=createdAt&limit=3', 'eva')

for (const name of ['acme', 'other']) {
  await post(`organization ${name}`, '/organizations', { name }, 'admin', name)
}
await post('membership', '/memberships', { organization: '<acme>', status: 'active', user: '<uma>' })
await post('invitation', '/memberships', { organization: '<other>', status: 'invited', user: '<uma>' })

const line = (product: string, quantity: number, more = {}) => ({ product: `<${product}>`, quantity, title: product, ...more })
const order = { country: 'DE', email: 'buyer@shop.test', organization: '<acme>' }
const orders: [string, object][] = [
  ['first', { ...order, lines: [line('cup', 2), line('gift', 1)] }],
  ['second', { ...order, country: undefined, discount: { type: 'percent', value: 10 }, lines: [line('cup', 3)] }],
  ['third', { ...order, country: 'XX', discount: { type: 'fixed', value: 5 }, lines: [line('pot', 1)], organization: '<other>' }],
  ['archived', { ...order, archived: true, lines: [] }],
  ['sold out', { ...order, lines: [line('pot', 2)] }],
  ['late', { ...order, deliveryDate: '2020-01-01T00:00:00.000Z', lines: [line('cup', 1)] }],
  ['soon', { ...order, deliveryDate: '2099-01-01T00:00:00.000Z' }],
  ['long', { ...order, deliveryDate: '2020-01-01T00:00:00.000Z', lines: Array(51).fill(line('cup', 1)) }],
  ['unknown product', { ...order, lines: [{ product: '0123456789abcdef01234567', quantity: 1 }] }],
  ['negative', { ...order, discount: { type: 'percent', value: 200 }, lines: [line('cup', 1)] }],
]
for (const [name, data] of orders) await post(`order ${name}`, '/orders', data, 'uma', name.replace(' ', '_'))
await ask('/orders?sort=number', 'uma')
await ask('/orders?sort=number&archived=true', 'uma')
await ask('/orders?sort=number', 'admin')
await ask('/orders')
await change('sent too early', '/orders/<first>', { status: 'sent' }, 'uma')
await change('paid', '/orders/<first>', { status: 'paid' }, 'uma')
await change('paid again', '/orders/<first>', { status: 'paid' }, 'uma')
await change('open again', '/orders/<first>', { status: 'open' }, 'uma')
await change('third', '/orders/<third>', { status: 'paid' }, 'uma')
await change('sent', '/orders/<first>', { status: 'sent' }, 'uma')
await ask('/products?sort=title&depth=0', 'eva')
await post('cancel a sent one', '/orders/<first>/cancel', undefined, 'uma')
await post('cancel one of others', '/orders/<third>/cancel', undefined, 'uma')
await post('cancel nothing', '/orders/nothing/cancel', undefined, 'uma')
await post('cancel', '/orders/<second>/cancel', undefined, 'uma')
await post('cancel again', '/orders/<second>/cancel', undefined, 'uma')
await step('delete an order', { as: 'admin', method: 'DELETE', path: '/orders/<second>' })
await ask('/orders/stats', 'uma')
await ask('/orders/stats?from=2099-01-01', 'uma')
await ask('/orders/stats?from=nothing', 'uma')
await ask('/orders/stats')

const headers = { 'x-forwarded-for': '10.0.0.1, 10.0.0.2' }
for (const body of [{ email: 'A@Shop.test', message: 'Hello', name: ' Ann ' }, { email: 'nobody', message: 'Hello', name: 'Ann' }, {}]) {
  await step('contact', { body, headers, method: 'POST', path: '/contact' })
}
await ask('/messages', 'admin')
await ask('/rates/eur')
await ask('/rates/EUR')
await ask('/rates/xxx')
await post('sync by a user', '/sync', undefined, 'uma')
await post('sync', '/sync')
for (let count = 0; count < 31; count++) await step(`rate ${count}`, { headers, path: '/rates/usd' })
await step('limit headers', { path: '/rates/usd' })
for (const name of ['cup', 'cup', 'gift', 'pot']) await post(`view ${name}`, `/views/<${name}>`, undefined, '')
await post('sync views', '/sync')
await post('view after sync', '/views/<cup>', undefined, '')
await ask('/products?sort=title&depth=0&select[title]=true&select[views]=true', 'eva')

await post('remind by a user', '/remind?days=0', undefined, 'uma')
await post('remind', '/remind?days=0')
await post('remind about older orders', '/remind')
await ask('/payload-jobs/run?queue=daily', 'admin')
await step('options', { method: 'OPTIONS', path: '/products' })
compare('calls', [calls.payload, calls.cargohold])
emails()
finish()
