import React from 'react'
import { createRoot } from 'react-dom/client'

import { LivePreviewPage } from '../live-preview/app-tanstack/components/LivePreviewPage/index.tsx'

const segments = location.pathname.split('/').slice(2).filter(Boolean).map(decodeURIComponent)
const collection = segments.length > 1 ? segments.shift() : 'pages'
const query = new URLSearchParams({
  depth: '2',
  draft: 'true',
  trash: 'true',
  'where[slug][equals]': segments.join('/') || 'home',
})
const response = await fetch(`/api/${collection}?${query}`)
const { docs } = await response.json()

createRoot(document.getElementById('site')!).render(
  <LivePreviewPage initialData={docs?.[0] ?? null} />,
)
