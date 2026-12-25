import type { ServerFunctionClient } from 'payload'
import type { ReactNode } from 'react'

import { t } from '@payloadcms/translations'

import { withDateLabels } from './dates.ts'
import { toReact } from './element.ts'
import { buildTable, type TableContext } from './server/table.tsx'

export type Boot = {
  basePath: string
  layout?: unknown
  page?: unknown
  routes: { admin: string; api: string; panel?: string }
  trailingSlash?: boolean
}

export type Layout = {
  providers?: ReactNode
} & Record<string, any>

export type PageView = {
  clientConfig: any
  collectionIcons?: Map<string, any>
  collectionSlug?: string
  documentSubViewType?: string
  globalSlug?: string
  locale?: string
  meta?: Meta
  notFound?: boolean
  permissions: any
  routeParams?: Record<string, unknown>
  templateClassName?: string
  templateProps: any
  templateType?: 'default' | 'minimal'
  type: 'view'
  user?: any
  view: React.ReactNode
  viewActions: React.ReactNode[]
  viewType: string
  visibleEntities: { collections: string[]; globals: string[] }
}

export type PageAnswer = PageView | { type: 'redirect'; url: string }

export type Meta = {
  description?: string
  icons?: { media?: string; rel?: string; sizes?: string; type?: string; url: string }[]
  keywords?: string
  openGraph?: {
    description?: string
    images?: { alt?: string; height?: number; url: string; width?: number }[]
    siteName?: string
    title?: string
  }
  robots?: string
  title?: string
}

export const boot: Boot = JSON.parse(document.getElementById('cargohold')!.textContent!)

const panelRoute = `${boot.basePath}${boot.routes.panel ?? `${boot.routes.api}/panel`}`

const request = async (path: string, body?: unknown, signal?: AbortSignal) => {
  const response = await fetch(`${panelRoute}/${path}`, {
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: 'include',
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    method: body === undefined ? 'GET' : 'POST',
    signal,
  })
  const text = await response.text()
  const answer = text ? JSON.parse(text) : undefined
  if (!response.ok) {
    throw new Error(answer?.errors?.[0]?.message ?? `${path} failed with status ${response.status}`)
  }
  return answer
}

const context = {} as TableContext

export const toLayout = async (value: unknown) => {
  const layout = {
    highContrastMode: false,
    isEmbedded: false,
    isNavOpen: false,
    languageOptions: [],
    shouldShowHelpTooltips: false,
    suppressHydrationWarning: false,
    translations: {},
    ...(await toReact<Layout>(value)),
  } as Layout
  const { clientConfig, dateFNSKey, fallbackLang, languageCode, permissions, translations } = layout
  Object.assign(context, {
    config: clientConfig,
    i18n: {
      dateFNSKey,
      fallbackLanguage: fallbackLang,
      language: languageCode,
      t: (key: string, vars?: Record<string, any>) => t({ key, translations, vars }),
      translations,
    },
    permissions,
  })
  return layout
}

export const toPage = async (value: unknown) => {
  const page = await toReact<PageAnswer>(value)
  if (page.type === 'redirect') {
    return page
  }
  context.config = page.clientConfig ?? context.config
  context.permissions = page.permissions ?? context.permissions
  return { ...page, viewActions: page.viewActions ?? [] }
}

export const getLayout = async (signal?: AbortSignal) =>
  toLayout(await request('layout', undefined, signal))

export const getPage = async (
  segments: string[],
  searchParams: Record<string, unknown>,
  signal?: AbortSignal,
) => toPage(await request('page', { searchParams, segments }, signal))

export const serverFunction: ServerFunctionClient = async ({ name, args, locale }) => {
  const answer = await toReact<any>(await request('server-function', { name, args, locale }))
  if (name === 'get-activity-widget-docs') {
    return withDateLabels(answer, context.i18n.language)
  }
  if (name !== 'table-state' || !answer?.table) {
    return answer
  }
  const { table, ...rest } = answer
  const { columnState, Table } = buildTable(context, {
    ...(args as any),
    ...table,
    data: rest.data,
  })
  return { ...rest, state: columnState, Table }
}
