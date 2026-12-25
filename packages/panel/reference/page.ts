import type { ImportMap, SanitizedConfig, ServerAdapter } from 'payload'

import {
  CollectionIconProvider,
  PageConfigProvider,
  PageLocaleProvider,
} from '@payloadcms/ui'
import { getRootLayoutData } from '@payloadcms/ui/layouts/Root/getRootLayoutData'
import { getVisibleEntities } from '@payloadcms/ui/shared'
import { createServerFunctionHandler } from '@payloadcms/ui/serverFunctions'
import { DefaultTemplate, MinimalTemplate } from '@payloadcms/ui/rsc'
import { NestProviders } from '@payloadcms/ui/layouts/NestProviders'
import { renderNotFoundPage } from '@payloadcms/ui/views/NotFound/page'
import { renderRoot } from '@payloadcms/ui/views/Root'
import { defaultAdminViews } from '@payloadcms/ui/views/Root/adminViews'
import { generatePageMetadata } from '@payloadcms/ui/views/Root/generatePageMetadata'
import { initI18n } from '@payloadcms/translations'
import { generateCookie, getRequestLanguage, parseCookies } from 'payload'
import { initAdminContext } from 'payload/internal'
import { createElement } from 'react'

import { toAdminPageMetadata } from '../../packages/tanstack-start/src/adapters/metadata.ts'

import { Children, describeTemplate, RenderedList } from './describe.ts'
import { nameOf } from './names.ts'
import { serialize } from './serialize.ts'
import { tables } from './table.ts'
import { children, search } from './tree.ts'

export type App = { config: SanitizedConfig; importMap: ImportMap }

type Navigation = { type?: 'notFound' | 'redirect'; url?: string }

const createAdapter = (
  request: Request,
  cookies: string[],
  navigation: Navigation,
): ServerAdapter => {
  const fail = (name: string) => () => {
    throw new Error(name)
  }
  const redirect = (url: string) => {
    Object.assign(navigation, { type: 'redirect', url })
    throw new Error(`redirect:${url}`)
  }
  const parsed = parseCookies(request.headers)
  return {
    forbidden: fail('Forbidden') as () => never,
    getCookies: () => ({
      get: (name) => (parsed.has(name) ? { name, value: parsed.get(name)! } : undefined),
      getAll: () => [...parsed].map(([name, value]) => ({ name, value })),
    }),
    getHeaders: () => request.headers,
    notFound: () => {
      navigation.type = 'notFound'
      throw new Error('not-found')
    },
    permanentRedirect: redirect as (url: string) => never,
    redirect: redirect as (url: string) => never,
    setCookie: (name, value, options) => {
      cookies.push(
        generateCookie({ ...options, name, returnCookieAsObject: false, value } as any) as string,
      )
    },
    unauthorized: fail('Unauthorized') as () => never,
  }
}

const contextFor = ({ config, importMap }: App, request: Request) => {
  const cookies: string[] = []
  const navigation: Navigation = {}
  const serverAdapter = createAdapter(request, cookies, navigation)
  const init = (args: any = {}) =>
    initAdminContext({
      configPromise: config,
      importMap,
      overrides: args.overrides,
      requestURL: request.url,
      serverAdapter,
    })
  return { cookies, init, navigation, serverAdapter }
}

const isLeftOut = (value: unknown) =>
  value === false ||
  value === null ||
  (typeof value === 'object' && Object.keys(value).length === 0)

const leaveOut = (answer: object) =>
  Object.fromEntries(Object.entries(answer).filter(([, value]) => !isLeftOut(value)))

export const getLayout = async (app: App, request: Request) => {
  const { cookies, permissions, req, user } = await contextFor(app, request).init()
  const data = await getRootLayoutData({
    cookies,
    importMap: app.importMap,
    permissions,
    req,
    user,
  })
  const configured = app.config.admin.components?.providers
  const providers =
    configured?.length &&
    NestProviders({
      children: createElement(Children),
      importMap: app.importMap,
      providers: configured,
      serverProps: {
        i18n: req.i18n,
        params: {},
        payload: req.payload,
        permissions,
        searchParams: {},
        server: req.server!,
        user: user ?? undefined,
      },
    } as any)
  return leaveOut(await serialize({ ...data, providers: providers || undefined }))
}

const metaOf = async ({ config }: App, request: Request, segments?: string[]) => {
  const i18n = await initI18n({
    config: config.i18n,
    context: 'client',
    language: getRequestLanguage({
      config,
      cookies: parseCookies(request.headers),
      headers: request.headers,
    }),
  })
  const { icons, openGraph, ...rest } = toAdminPageMetadata(
    await generatePageMetadata({
      adminViews: defaultAdminViews as any,
      config: {
        ...config,
        admin: {
          ...config.admin,
          meta: {
            ...config.admin.meta,
            defaultOGImageType:
              config.admin.meta.defaultOGImageType === 'dynamic'
                ? 'static'
                : config.admin.meta.defaultOGImageType,
          },
        },
      },
      i18n: i18n as any,
      params: { segments } as any,
    }),
  )
  const isDefault = ({ url }: { url: string }) => url.includes('/__reference/')
  return {
    ...rest,
    icons: icons?.every(isDefault) ? undefined : icons,
    openGraph: openGraph && {
      ...openGraph,
      images: openGraph.images?.every(isDefault) ? undefined : (openGraph.images ?? []),
    },
  }
}

const templateOfAppView = async (init: any, view: any) => {
  const [element] = children(view)
  if (!element?.type?.$$id || !nameOf(element.type.$$id).startsWith('/')) {
    return {}
  }
  const { permissions, req, user } = await init()
  return describeTemplate({
    i18n: req.i18n,
    locale: req.locale,
    params: {},
    payload: req.payload,
    permissions,
    req,
    searchParams: {},
    user,
    viewActions: [],
    visibleEntities: getVisibleEntities({ req }),
  })
}

const describePage = async (tree: any, init: any, extra: object) => {
  const icons = search(tree, CollectionIconProvider)
  const config = search(tree, PageConfigProvider)
  const locale = search(tree, PageLocaleProvider)
  const template = search(tree, DefaultTemplate)
  const minimal = search(tree, MinimalTemplate)
  const { props } = template ?? {}
  const view = template
    ? props.children
    : minimal
      ? minimal.props.children
      : locale
        ? locale.props.children
        : tree
  const { viewActions = [], ...templateProps } = template
    ? await describeTemplate(props)
    : minimal
      ? {}
      : await templateOfAppView(init, view)
  const answer = await serialize({
    ...extra,
    clientConfig: config?.props.config,
    collectionIcons: icons?.props.icons,
    collectionSlug: props?.collectionSlug,
    documentSubViewType: props?.documentSubViewType,
    globalSlug: props?.globalSlug,
    locale: locale?.props.locale,
    permissions: props?.permissions,
    templateClassName: minimal?.props.className,
    templateProps,
    templateType: template ? 'default' : minimal ? 'minimal' : undefined,
    type: 'view',
    user: props?.user,
    view,
    viewActions,
    viewType: props?.viewType ?? '',
    visibleEntities: props?.visibleEntities ?? { collections: [], globals: [] },
  })
  return leaveOut(answer)
}

export const getPage = async (
  app: App,
  request: Request,
  { searchParams = {}, segments = [] }: { searchParams?: any; segments?: string[] },
) => {
  const { init, navigation, serverAdapter } = contextFor(app, request)
  const params = Promise.resolve({ segments: segments.length ? segments : undefined }) as any
  const shared = {
    config: Promise.resolve(app.config),
    importMap: app.importMap,
    initAdminContext: init as any,
    params,
    searchParams: Promise.resolve(searchParams),
  }
  const meta = await metaOf(app, request, segments)
  try {
    const tree = await renderRoot({
      ...shared,
      adminViews: defaultAdminViews,
      notFound: serverAdapter.notFound,
      redirect: serverAdapter.redirect,
    })
    const page = await describePage(tree, init, { meta })
    if (!navigation.type) {
      return page
    }
  } catch (error) {
    if (!navigation.type) {
      throw error
    }
  }
  if (navigation.type === 'redirect') {
    return { type: 'redirect', url: navigation.url }
  }
  return describePage(await renderNotFoundPage(shared), init, { meta, notFound: true })
}

const describeResult = (name: string, result: any) => {
  if (name === 'render-list' && result?.List) {
    return { ...result, List: createElement(RenderedList, { tree: result.List }) }
  }
  if (name === 'table-state' && result?.state) {
    const { state, Table, ...rest } = result
    return { ...rest, table: tables.get(state) }
  }
  return result
}

export const callServerFunction = async (app: App, request: Request, call: any) => {
  const { cookies, init } = contextFor(app, request)
  const handle = createServerFunctionHandler({ initAdminContext: init as any })
  const { args } = call
  const result: any = await handle({
    ...call,
    args: call.name === 'schedule-publish' && args.date ? { ...args, date: new Date(args.date) } : args,
    config: Promise.resolve(app.config),
    importMap: app.importMap,
  })
  return { cookies, result: await serialize(describeResult(call.name, result)) }
}
