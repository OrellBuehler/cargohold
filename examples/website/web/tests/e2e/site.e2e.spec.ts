import type { APIRequestContext, Page } from '@playwright/test'
import { expect, test } from '@playwright/test'

import { login } from '../helpers/login'
import { cleanupTestUser, seedTestUser, testUser } from '../helpers/seedUser'

const site = 'http://localhost:3000'

test.describe.serial('Website with the content of Cargohold', () => {
  let api: APIRequestContext
  let page: Page
  let post: { id: number; slug: string; title: string }

  const change = async (data: object, query = '') => {
    const answer = await api.patch(`${site}/api/posts/${post.id}${query}`, { data })
    expect(answer.status()).toBe(200)
  }

  test.beforeAll(async ({ browser }) => {
    await seedTestUser()
    const context = await browser.newContext()
    page = await context.newPage()
    api = page.request
    await login({ page, user: testUser })
    expect((await api.post(`${site}/api/seed`)).status()).toBe(200)
    const { docs } = await (await api.get(`${site}/api/posts?sort=slug&limit=1&depth=0`)).json()
    post = docs[0]
  })

  test.afterAll(async () => {
    await cleanupTestUser()
  })

  test('shows a published change at once', async ({ page: visitor }) => {
    await visitor.goto(`${site}/posts/${post.slug}`)
    await expect(visitor.locator('h1')).toHaveText(post.title)

    await change({ _status: 'published', title: 'Changed in Cargohold' })

    await expect(async () => {
      await visitor.goto(`${site}/posts/${post.slug}`)
      await expect(visitor.locator('h1')).toHaveText('Changed in Cargohold', { timeout: 500 })
    }).toPass({ timeout: 10_000 })
  })

  test('shows a draft only in the preview of a user', async ({ page: visitor }) => {
    await change({ _status: 'draft', title: 'Only a draft' }, '?draft=true')

    await page.goto(`${site}/admin/collections/posts/${post.id}`)
    const popup = page.context().waitForEvent('page')
    await page.locator('#preview-button').click({ modifiers: ['ControlOrMeta'] })
    const preview = await popup
    await expect(preview.locator('h1')).toHaveText('Only a draft')

    const link = `${site}/next/preview?path=/posts/${post.slug}&previewSecret=preview-secret`
    const refused = await visitor.goto(link)
    expect(refused?.status()).toBe(403)
    await visitor.goto(`${site}/posts/${post.slug}`)
    await expect(visitor.locator('h1')).toHaveText('Changed in Cargohold')
    await preview.goto(`${site}/next/exit-preview`)
    await preview.close()
  })

  test('takes a page offline', async ({ page: visitor }) => {
    await change({ _status: 'published', title: post.title })
    await change({ _status: 'draft' })
    await expect(async () => {
      const answer = await visitor.goto(`${site}/posts/${post.slug}`)
      expect(answer?.status()).toBe(404)
    }).toPass({ timeout: 10_000 })
    await change({ _status: 'published' })
  })

  test('follows a redirect of the admin panel', async ({ page: visitor }) => {
    await api.delete(`${site}/api/redirects?where[from][equals]=/old-address`)
    const answer = await api.post(`${site}/api/redirects`, {
      data: {
        from: '/old-address',
        to: { reference: { relationTo: 'posts', value: post.id }, type: 'reference' },
      },
    })
    expect(answer.status()).toBe(201)
    await expect(async () => {
      await visitor.goto(`${site}/old-address`)
      await expect(visitor).toHaveURL(`${site}/posts/${post.slug}`, { timeout: 500 })
    }).toPass({ timeout: 10_000 })
  })

  test('finds a post', async ({ page: visitor }) => {
    await visitor.goto(`${site}/search`)
    await visitor.locator('#search').fill(post.title.split(' ')[0])
    await expect(visitor.getByRole('link', { name: post.title })).toBeVisible()
  })

  test('stores the contact form', async ({ page: visitor }) => {
    await visitor.goto(`${site}/contact`)
    await visitor.locator('#full-name').fill('Ada Lovelace')
    await visitor.locator('#email').fill('ada@example.com')
    await visitor.locator('#phone').fill('41')
    await visitor.locator('#message').fill('Hello')
    await visitor.getByRole('button', { name: 'Submit' }).click()
    await expect(visitor.getByText('The contact form has been submitted')).toBeVisible()

    const { docs } = await (await api.get(`${site}/api/form-submissions?limit=1`)).json()
    expect(docs[0].submissionData).toContainEqual(
      expect.objectContaining({ field: 'full-name', value: 'Ada Lovelace' }),
    )
  })

  test('shows changes while typing in the live preview', async () => {
    const { docs } = await (await api.get(`${site}/api/pages?where[slug][equals]=home`)).json()
    await page.goto(`${site}/admin/collections/pages/${docs[0].id}`)
    await page.locator('#live-preview-toggler').click()
    const preview = page.frameLocator('#live-preview-iframe')
    await expect(preview.locator('h1').first()).toBeVisible()
    const text = page.locator('[data-lexical-editor] h1').first()
    await text.click()
    await page.keyboard.press('End')
    await page.keyboard.type(' live')
    await expect(preview.locator('h1').first()).toContainText('live')
  })
})
