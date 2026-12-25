import { useLayoutEffect } from 'react'

import type { Layout, Meta } from './api.ts'

import faviconDark from './assets/payload-favicon-dark.png'
import faviconLight from './assets/payload-favicon-light.png'
import staticOGImage from './assets/static-og-image.png'

const assetURL = (file: string) => new URL(file, import.meta.url).href

const defaultIcons: NonNullable<Meta['icons']> = [
  { sizes: '32x32', type: 'image/png', url: assetURL(faviconDark) },
  {
    media: '(prefers-color-scheme: dark)',
    sizes: '32x32',
    type: 'image/png',
    url: assetURL(faviconLight),
  },
]

export const Head = ({ layout, meta = {} }: { layout: Layout; meta?: Meta }) => {
  useLayoutEffect(() => {
    document.documentElement.lang = layout.languageCode
    document.documentElement.dir = layout.dir
  }, [layout.dir, layout.languageCode])

  const { openGraph: og } = meta
  const images = og && (og.images ?? [
    { alt: og.title, height: 480, url: assetURL(staticOGImage), width: 640 },
  ])
  const image = images?.[0]

  const names = {
    description: meta.description,
    keywords: meta.keywords,
    robots: meta.robots,
    'twitter:card': image && 'summary_large_image',
    'twitter:description': og?.description,
    'twitter:image': image?.url,
    'twitter:title': og?.title,
  }
  const properties = [
    ['og:title', og?.title],
    ['og:description', og?.description],
    ['og:site_name', og?.siteName],
    ...(images ?? []).flatMap(({ alt, height, url, width }) => [
      ['og:image', url],
      ['og:image:width', width],
      ['og:image:height', height],
      ['og:image:alt', alt],
    ]),
  ]

  return (
    <>
      {meta.title && <title>{meta.title}</title>}
      {Object.entries(names).map(
        ([name, content]) => content && <meta content={content} key={name} name={name} />,
      )}
      {properties.map(
        ([property, content], index) =>
          content && <meta content={String(content)} key={index} property={String(property)} />,
      )}
      {(meta.icons ?? defaultIcons).map(({ url, rel = 'icon', ...icon }) => (
        <link key={`${url}${icon.media}`} {...icon} href={url} rel={rel} />
      ))}
    </>
  )
}
