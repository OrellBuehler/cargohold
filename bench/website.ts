import type { Load } from './measure'

const login = { email: 'dev@example.com', password: 'test' }

export default {
  template: 'website',
  crate: 'website',
  folder: 'examples/website',
  panel: 'examples/website/target/cargohold-panel/dist',
  web: 'examples/website/web',
  user: { ...login, name: 'Dev' },
  seed: { original: '/next/seed', ported: '/api/seed' },
  warmUp: '/api/posts?limit=1',
  requests: [
    { name: 'List of posts', path: '/api/posts?limit=10&depth=1' },
    { name: 'Home page with all relations', path: '/api/pages?where[slug][equals]=home&depth=2' },
    {
      name: 'GraphQL list of titles',
      method: 'POST',
      path: '/api/graphql',
      body: { query: '{ Posts(limit: 10) { docs { id title slug publishedAt } } }' },
    },
    { name: 'Image of 47 KB', path: '/api/media/file/image-hero1.webp' },
    {
      name: 'Change of a category',
      method: 'PATCH',
      path: '/api/categories/1?depth=0',
      body: { title: 'Technology' },
      user: true,
    },
  ] satisfies Load[],
  login: { path: '/api/users/login', body: login },
  upload: { path: '/api/media', file: 'examples/website/src/seed/image-hero1.webp' },
  change: {
    path: '/api/categories?limit=1',
    original: {
      file: 'src/collections/Categories.ts',
      from: 'read: anyone,',
      to: 'read: () => false,',
    },
    ported: {
      file: 'examples/website/src/app/collections/categories.rs',
      from: '.read_access(|_| true)',
      to: '.read_access(|_| false)',
    },
  },
}
