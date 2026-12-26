import path from 'node:path'

import type { Post } from '@/payload-types'

import { runInApp } from './app'

const image = path.resolve(import.meta.dirname, '../../../src/seed/image-post1.webp')

export const relatedPostsFixture = {
  categorySlug: 'test-category',
  categoryTitle: 'Test Category',
  imageAlt: 'Test image',
  postSlug: 'test-post-with-related-posts',
  postTitle: 'Test Post With Related Posts',
  relatedPostSlug: 'test-related-post',
  relatedPostTitle: 'Test Related Post',
}

async function create(slug: string, data: object, file?: string): Promise<number> {
  const { docs } = await runInApp('createDocuments', { documents: [{ data, file }], slug })
  return docs[0].id
}

/**
 * Creates a published post that links to one related post, where the related
 * post has both an SEO image and a category. Gives the related-post cards on
 * the post page something to render.
 */
export async function seedRelatedPosts(): Promise<void> {
  await cleanupRelatedPosts()

  const categoryID = await create('categories', {
    slug: relatedPostsFixture.categorySlug,
    title: relatedPostsFixture.categoryTitle,
  })

  const imageID = await create('media', { alt: relatedPostsFixture.imageAlt }, image)

  const relatedPostID = await create('posts', {
    _status: 'published',
    categories: [categoryID],
    content: buildContent('Related post content.'),
    meta: { image: imageID },
    slug: relatedPostsFixture.relatedPostSlug,
    title: relatedPostsFixture.relatedPostTitle,
  })

  await create('posts', {
    _status: 'published',
    content: buildContent('Post content.'),
    relatedPosts: [relatedPostID],
    slug: relatedPostsFixture.postSlug,
    title: relatedPostsFixture.postTitle,
  })
}

export async function cleanupRelatedPosts(): Promise<void> {
  const { categorySlug, imageAlt, postSlug, relatedPostSlug } = relatedPostsFixture

  await runInApp('deleteDocuments', {
    slug: 'posts',
    where: { slug: { in: [postSlug, relatedPostSlug] } },
  })
  await runInApp('deleteDocuments', {
    slug: 'categories',
    where: { slug: { equals: categorySlug } },
  })
  await runInApp('deleteDocuments', { slug: 'media', where: { alt: { equals: imageAlt } } })
}

function buildContent(text: string): Post['content'] {
  return {
    root: {
      type: 'root',
      children: [
        {
          type: 'paragraph',
          children: [
            {
              type: 'text',
              detail: 0,
              format: 0,
              mode: 'normal',
              style: '',
              text,
              version: 1,
            },
          ],
          direction: null,
          format: '',
          indent: 0,
          textFormat: 0,
          textStyle: '',
          version: 1,
        },
      ],
      direction: null,
      format: '',
      indent: 0,
      version: 1,
    },
  }
}
