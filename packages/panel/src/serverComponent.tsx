import type { ClientConfig } from 'payload'

import {
  NotFoundClient,
  useAuth,
  useConfig,
  useDocumentInfo,
  useEntityVisibility,
  useForm,
  useLocale,
  useParams,
  useRouter,
  useSearchParams,
  useTranslation,
} from '@payloadcms/ui'
import { PayloadSDK } from '@payloadcms/sdk'
import { formatAdminURL } from 'payload/shared'
import { type ComponentType, type ReactNode, useEffect, useMemo, useState } from 'react'

import { boot } from './api.ts'
import { NotFound, notFound, Redirect, redirect } from './redirect.ts'
import { searchParamsOf, useNavigation } from './router.tsx'

type Props = Record<string, any>

const logger = {
  debug: console.debug,
  error: console.error,
  fatal: console.error,
  info: console.info,
  trace: console.debug,
  warn: console.warn,
}

const createPayload = (config: ClientConfig) =>
  Object.assign(new PayloadSDK({ baseURL: `${boot.basePath}${boot.routes.api}` }), {
    collections: Object.fromEntries(
      config.collections.map((collection) => [collection.slug, { config: collection }]),
    ),
    config,
    globals: { config: config.globals },
    importMap: {},
    logger,
  })

const useServerProps = (props: Props): Props => {
  const { page } = useNavigation().state
  const { config } = useConfig()
  const { permissions, user } = useAuth()
  const { i18n } = useTranslation()
  const locale = useLocale()
  const params = useParams()
  const search = useSearchParams()
  const { visibleEntities } = useEntityVisibility()
  const { id, collectionSlug, globalSlug } = useDocumentInfo()
  const form = useForm()
  const payload = useMemo(() => createPayload(config), [config])

  const searchParams = searchParamsOf({ searchParams: search })
  const refuse = () =>
    redirect(
      formatAdminURL({
        adminRoute: config.routes.admin,
        path: config.admin.routes.unauthorized,
      }),
    )
  const req = {
    context: {},
    headers: new Headers(),
    i18n,
    locale: locale?.code,
    pathname: window.location.pathname,
    payload,
    query: searchParams,
    searchParams: search,
    server: {
      forbidden: refuse,
      notFound,
      permanentRedirect: redirect,
      redirect,
      unauthorized: refuse,
    },
    t: i18n.t,
    url: window.location.href,
    user,
  }
  const collectionConfig = config.collections.find(({ slug }) => slug === page.collectionSlug)
  const globalConfig = config.globals.find(({ slug }) => slug === page.globalSlug)
  const lazy: Record<string, () => unknown> = {
    id: () => id,
    clientConfig: () => config,
    clientField: () => props.field,
    collectionConfig: () => collectionConfig,
    collectionSlug: () => collectionSlug,
    data: () => form.getData?.(),
    docID: () => id,
    globalConfig: () => globalConfig,
    globalSlug: () => globalSlug,
    i18n: () => i18n,
    initPageResult: () => ({
      collectionConfig,
      docID: id,
      globalConfig,
      locale,
      permissions,
      req,
      visibleEntities: page.visibleEntities ?? visibleEntities,
    }),
    locale: () => locale,
    params: () => params,
    payload: () => payload,
    permissions: () => permissions,
    req: () => req,
    searchParams: () => searchParams,
    server: () => req.server,
    siblingData: () => (props.path ? form.getSiblingData?.(props.path) : undefined),
    user: () => user,
    value: () => (props.field?.name ? form.getData?.()[props.field.name] : undefined),
  }
  const all = { ...props }
  for (const [name, get] of Object.entries(lazy)) {
    if (!(name in props)) {
      Object.defineProperty(all, name, { enumerable: true, get })
    }
  }
  return all
}

const RedirectTo = ({ url }: { url: string }) => {
  const router = useRouter()
  useEffect(() => {
    void router.replace(url)
  }, [router, url])
  return null
}

const handle = (error: unknown) => {
  if (error instanceof Redirect) {
    return <RedirectTo url={error.url} />
  }
  if (error instanceof NotFound) {
    return <NotFoundClient />
  }
  throw error
}

const AsyncFunction = (async () => undefined).constructor

export const serverComponent = (component: unknown): ComponentType<any> => {
  if (typeof component !== 'function') {
    return component as ComponentType<any>
  }
  if (component instanceof AsyncFunction) {
    return function AsyncServerComponent(props: Props) {
      const all = useServerProps(props)
      const [state, setState] = useState<{ error?: unknown; node?: ReactNode }>({})
      useEffect(() => {
        let isCurrent = true
        const set = (next: typeof state) => isCurrent && setState(next)
        component(all).then(
          (node: ReactNode) => set({ node }),
          (error: unknown) => set({ error }),
        )
        return () => {
          isCurrent = false
        }
      }, [props])
      return state.error ? handle(state.error) : state.node
    }
  }
  return function ServerComponent(props: Props) {
    const all = useServerProps(props)
    try {
      return component(all)
    } catch (error) {
      return handle(error)
    }
  }
}
