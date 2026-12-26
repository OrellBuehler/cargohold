import type { APIRequestContext, Page } from '@playwright/test'
import { expect, test } from '@playwright/test'

import { login } from '../helpers/login'
import { cleanupTestUser, seedTestUser, testUser } from '../helpers/seedUser'

const site = 'http://localhost:3000'

test.describe.serial('Shop with the content of Cargohold', () => {
  let api: APIRequestContext
  let page: Page

  const find = async (path: string) => (await (await api.get(`${site}/api/${path}`)).json()).docs[0]

  const change = async (path: string, data: object) => {
    const answer = await api.patch(`${site}/api/${path}`, { data })
    expect(answer.status()).toBe(200)
  }

  test.beforeAll(async ({ browser }) => {
    await seedTestUser()
    const context = await browser.newContext()
    page = await context.newPage()
    api = page.request
    await login({ page, user: testUser })
    expect((await api.post(`${site}/api/seed`)).status()).toBe(200)
  })

  test.afterAll(async () => {
    await cleanupTestUser()
  })

  test('shows, sorts and finds products', async ({ page: visitor }) => {
    const names = visitor.locator('div.grid > a div.font-mono > div:first-child')
    await visitor.goto(`${site}/shop`)
    await expect(names).toHaveText(['Hat', 'Tshirt'])
    const image = visitor.locator('div.grid > a img').first()
    await expect(image).toHaveJSProperty('complete', true)
    expect(await image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0)

    await visitor.getByText('Price: High to low').click()
    await expect(names).toHaveText(['Tshirt', 'Hat'])

    await visitor.goto(`${site}/shop?q=adventures`)
    await expect(visitor.getByText('Showing 2 results for')).toBeVisible()
    await visitor.goto(`${site}/shop?q=tshirt`)
    await expect(names).toHaveText(['Tshirt'])
  })

  test('shows a published change at once', async ({ page: visitor }) => {
    const home = await find('pages?where[slug][equals]=home&depth=0')
    await visitor.goto(site)
    await expect(visitor).toHaveTitle(home.meta.title)

    await change(`pages/${home.id}`, {
      _status: 'published',
      meta: { ...home.meta, title: 'Changed in Cargohold' },
    })
    await expect(async () => {
      await visitor.goto(site)
      await expect(visitor).toHaveTitle('Changed in Cargohold', { timeout: 500 })
    }).toPass({ timeout: 10_000 })
    await change(`pages/${home.id}`, { _status: 'published', meta: home.meta })
  })

  test('shows a draft only in the preview of an admin', async ({ page: visitor }) => {
    const { id } = await find('products?where[slug][equals]=hat&depth=0')
    await change(`products/${id}?draft=true`, { _status: 'draft', title: 'Only a draft' })

    await page.goto(`${site}/admin/collections/products/${id}`)
    const popup = page.context().waitForEvent('page')
    await page.locator('#preview-button').click({ modifiers: ['ControlOrMeta'] })
    const preview = await popup
    await expect(preview.locator('h1')).toHaveText('Only a draft')
    await preview.goto(`${site}/next/exit-preview`)
    await preview.close()

    const link = `${site}/next/preview?path=/products/hat&previewSecret=preview-secret`
    expect((await visitor.goto(link))?.status()).toBe(403)
    await visitor.goto(`${site}/products/hat`)
    await expect(visitor.locator('h1')).toHaveText('Hat')
  })

  test('shows customers their own orders and addresses', async ({ page: customer }) => {
    const other = await api.post(`${site}/api/orders`, {
      data: { amount: 100, currency: 'USD', customerEmail: 'other@example.com', items: [] },
    })
    const { doc } = await other.json()

    await customer.goto(`${site}/login`)
    await customer.locator('input[name="email"]').fill('customer@example.com')
    await customer.locator('input[name="password"]').fill('password')
    await customer.locator('button[type="submit"]').click()
    await customer.waitForURL(/\/account/)

    await customer.goto(`${site}/orders`)
    const orders = customer.getByRole('link', { name: 'View Order' })
    await expect(orders).toHaveCount(2)
    await orders.first().click()
    await expect(customer.locator('h1')).toContainText('Order #')
    await expect(customer.getByText('Shipping Address')).toBeVisible()

    await customer.goto(`${site}/account/addresses`)
    await expect(customer.getByText('48 Great Portland St')).toBeVisible()

    expect((await customer.goto(`${site}/orders/${doc.id}`))?.status()).toBe(404)
  })

  test('shows a guest the order from the link in the email', async ({ page: guest }) => {
    const email = 'guest+1@example.com'
    const variant = await find('variants?depth=0')
    const answer = await api.post(`${site}/api/orders`, {
      data: {
        amount: 4999,
        currency: 'USD',
        customerEmail: email,
        items: [{ product: variant.product, quantity: 1, variant: variant.id }],
        status: 'processing',
      },
    })
    const { doc: order } = await answer.json()

    await guest.goto(`${site}/find-order`)
    await guest.locator('#email').fill(email)
    await guest.locator('#orderID').fill(String(order.id))
    await guest.getByRole('button', { name: 'Find order' }).click()
    await expect(guest.getByText('Check your email')).toBeVisible()

    const link = (token: string) =>
      `${site}/orders/${order.id}?email=${encodeURIComponent(email)}&accessToken=${token}`
    expect((await guest.goto(link('wrong')))?.status()).toBe(404)
    expect((await guest.goto(`${site}/orders/${order.id}`))?.status()).toBe(404)
    await guest.goto(link(order.accessToken))
    await expect(guest.locator('h1')).toHaveText(`Order #${order.id}`)
    await expect(guest.getByText('Tshirt')).toBeVisible()
  })
})
