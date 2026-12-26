import type { LinkAdapterProps, RouterAdapterComponent } from 'payload'

import { RouterAdapterContext, useRouteTransition } from '@payloadcms/ui'
import {
  createContext,
  startTransition,
  use,
  useCallback,
  useEffect,
  useInsertionEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'

import { boot, getLayout, getPage, type Layout, type PageView, toLayout, toPage } from './api.ts'
import { ReturningContext } from './server/DocumentInfoProvider.tsx'

type Arrival = { mode: Mode; signal: AbortSignal; target: URL; url: URL }

export type State = {
  arrival?: Arrival
  layout: Layout
  page: PageView
  pathname: string
  scroll?: number
  search: string
}

type Mode = 'pop' | 'push' | 'refresh' | 'replace'

type Navigation = {
  hold: { current: () => () => void }
  load: (target: URL, mode: Mode, scroll?: boolean) => Promise<void>
  refresh: () => Promise<void>
  setURL: (url: URL) => void
  state: State
}

const NavigationContext = createContext<Navigation | null>(null)

export const useNavigation = () => use(NavigationContext)!

const { basePath } = boot
const adminRoute = boot.routes.admin.replace(/\/$/, '')

const withoutBasePath = (pathname: string) =>
  basePath && (pathname === basePath || pathname.startsWith(`${basePath}/`))
    ? pathname.slice(basePath.length) || '/'
    : pathname

const withBasePath = (href: string) =>
  basePath && href.startsWith('/') && href !== basePath && !href.startsWith(`${basePath}/`)
    ? `${basePath}${href}`
    : href

const toURL = (href: string) => new URL(withBasePath(href), window.location.href)

const isAdmin = (url: URL) => {
  const pathname = withoutBasePath(url.pathname)
  const isAPI = pathname === boot.routes.api || pathname.startsWith(`${boot.routes.api}/`)
  return (
    url.origin === window.location.origin &&
    !isAPI &&
    (pathname === (adminRoute || '/') || pathname.startsWith(`${adminRoute}/`))
  )
}

export const segmentsOf = (pathname: string) =>
  pathname.slice(adminRoute.length).split('/').filter(Boolean).map(decodeURIComponent)

export const searchParamsOf = ({ searchParams }: Pick<URL, 'searchParams'>) =>
  Object.fromEntries(
    [...new Set(searchParams.keys())].map((key) => {
      const values = searchParams.getAll(key)
      return [key, values.length > 1 ? values : values[0]!]
    }),
  )

const loadPage = (url: URL, signal?: AbortSignal) =>
  getPage(segmentsOf(withoutBasePath(url.pathname)), searchParamsOf(url), signal)

const locationOf = (url: URL) => ({
  pathname: withoutBasePath(url.pathname),
  search: url.search,
})

const scrollKey = () => `cargohold-scroll-${window.history.state?.entry ?? 0}`

const saveScroll = () => {
  try {
    sessionStorage.setItem(scrollKey(), String(window.scrollY))
  } catch {
    return
  }
}

const savedScroll = () => Number(sessionStorage.getItem(scrollKey()) ?? 0)

const pushState = window.history.pushState.bind(window.history)
const replaceState = window.history.replaceState.bind(window.history)

const staysHere = ({ mode, target, url }: Pick<Arrival, 'mode' | 'target' | 'url'>) =>
  mode === 'refresh' && url === target

const newEntry = () => ({ entry: crypto.randomUUID() })

const maxRedirects = 10

const resolve = async (target: URL, signal?: AbortSignal) => {
  let url = target
  for (let count = 0; count < maxRedirects; count++) {
    if (!isAdmin(url)) {
      return { page: undefined, url }
    }
    const answer = await loadPage(url, signal)
    if (answer.type !== 'redirect') {
      return { page: answer, url }
    }
    url = toURL(answer.url)
  }
  throw new Error(`Too many redirects from ${target.pathname}`)
}

const resolveFirst = async (url: URL) => {
  if (!boot.page) {
    return resolve(url)
  }
  const page = await toPage(boot.page)
  return page.type === 'view' ? { page, url } : resolve(url)
}

export const loadInitialState = async (): Promise<State | undefined> => {
  const [layout, { page, url }] = await Promise.all([
    boot.layout ? toLayout(boot.layout) : getLayout(),
    resolveFirst(new URL(window.location.href)),
  ])
  if (!page) {
    window.location.replace(url)
    return
  }
  if (url.href !== window.location.href) {
    replaceState(window.history.state, '', url)
  }
  return { layout, page, ...locationOf(url), scroll: savedScroll() }
}

export const Navigator = ({
  children,
  initial,
}: {
  children: (state: State) => React.ReactNode
  initial: State
}) => {
  const [state, setState] = useState(initial)
  const [isReturning, setIsReturning] = useState(false)
  const controller = useRef<AbortController>(undefined)
  const pending = useRef<{ mode: Mode; scroll: boolean; signal: AbortSignal; target: URL }>(undefined)
  const current = useRef<Pick<State, 'pathname' | 'search'>>(initial)
  const hold = useRef<() => () => void>(() => () => undefined)

  const load = useCallback(async (target: URL, mode: Mode, scroll = true, fresh = false) => {
    if (!isAdmin(target)) {
      window.location[mode === 'replace' ? 'replace' : 'assign'](target)
      return
    }
    controller.current?.abort()
    const { signal } = (controller.current = new AbortController())
    pending.current = { mode, scroll, signal, target }
    setIsReturning(mode === 'pop' && locationOf(target).pathname === current.current.pathname)
    const release = hold.current()
    try {
      const [layout, { page, url }] = await Promise.all([
        fresh ? getLayout(signal) : undefined,
        resolve(target, signal),
      ])
      if (signal.aborted) {
        return
      }
      if (!page) {
        window.location.assign(url)
        return
      }
      if (mode === 'push') {
        saveScroll()
      }
      const position =
        mode === 'pop' ? savedScroll() : mode === 'refresh' || !scroll ? undefined : 0
      const arrival = { mode, signal, target, url }
      startTransition(() => {
        setIsReturning(false)
        setState((previous) => ({
          ...previous,
          ...(!staysHere(arrival) && locationOf(url)),
          arrival,
          layout: layout ?? previous.layout,
          page,
          scroll: position,
        }))
      })
    } catch (error) {
      if (!signal.aborted) {
        pending.current = undefined
        console.error(error)
        if (mode !== 'refresh') {
          window.location.assign(target)
        }
      }
    } finally {
      release()
    }
  }, [])

  const shown = useRef<Arrival>(undefined)
  useInsertionEffect(() => {
    const { arrival } = state
    if (!arrival || arrival === shown.current) {
      return
    }
    shown.current = arrival
    const { mode, signal, target, url } = arrival
    if (signal.aborted) {
      return
    }
    pending.current = undefined
    if (staysHere(arrival)) {
      return
    }
    current.current = locationOf(url)
    if (mode === 'push' && url.href !== window.location.href) {
      pushState(newEntry(), '', target)
    }
    replaceState(window.history.state ?? newEntry(), '', url)
  }, [state])

  const refresh = useCallback(() => {
    const { mode, scroll, target } = pending.current ?? {
      mode: 'refresh' as const,
      scroll: true,
      target: new URL(window.location.href),
    }
    return load(target, mode, scroll, true)
  }, [load])

  const followURL = useCallback(() => {
    const location = locationOf(new URL(window.location.href))
    const { pathname, search } = current.current
    if (location.pathname === pathname && location.search === search) {
      return
    }
    current.current = location
    startTransition(() =>
      setState((previous) =>
        previous.arrival === shown.current
          ? { ...previous, ...location, scroll: undefined }
          : previous,
      ),
    )
  }, [])

  const setURL = useCallback(
    (url: URL) => {
      replaceState(window.history.state, '', url)
      followURL()
    },
    [followURL],
  )

  useEffect(() => {
    window.history.scrollRestoration = 'manual'
    const onPop = () => {
      const url = new URL(window.location.href)
      const isCurrent = (target: URL) => {
        const { pathname, search } = locationOf(target)
        return pathname === current.current.pathname && search === current.current.search
      }
      if (!isCurrent(url)) {
        void load(url, 'pop')
      } else if (pending.current && !isCurrent(pending.current.target)) {
        controller.current?.abort()
        pending.current = undefined
        setIsReturning(false)
      }
    }
    window.history.pushState = (data, unused, url) => {
      pushState(data ?? newEntry(), unused, url)
      followURL()
    }
    window.history.replaceState = (data, unused, url) => {
      replaceState(data ?? window.history.state, unused, url)
      followURL()
    }
    window.addEventListener('popstate', onPop)
    window.addEventListener('pagehide', saveScroll)
    return () => {
      Object.assign(window.history, { pushState, replaceState })
      window.removeEventListener('popstate', onPop)
      window.removeEventListener('pagehide', saveScroll)
    }
  }, [followURL, load])

  useLayoutEffect(() => {
    if (state.scroll !== undefined) {
      window.scrollTo(0, state.scroll)
    }
  }, [state])

  const value = useMemo(
    () => ({ hold, load, refresh, setURL, state }),
    [load, refresh, setURL, state],
  )

  return (
    <NavigationContext value={value}>
      <ReturningContext value={isReturning}>{children(state)}</ReturningContext>
    </NavigationContext>
  )
}

const Link = ({ children, href, prefetch, replace, scroll, ...rest }: LinkAdapterProps) => {
  const { load } = useNavigation()
  const { onClick, target } = rest
  return (
    <a
      {...rest}
      href={withBasePath(href)}
      onClick={(event) => {
        onClick?.(event)
        if (
          event.defaultPrevented ||
          event.button !== 0 ||
          event.metaKey ||
          event.ctrlKey ||
          event.shiftKey ||
          event.altKey ||
          (target && target !== '_self') ||
          rest.download !== undefined ||
          !isAdmin(toURL(href))
        ) {
          return
        }
        event.preventDefault()
        void load(toURL(href), replace ? 'replace' : 'push', scroll)
      }}
    >
      {children}
    </a>
  )
}

export const RouterAdapter: RouterAdapterComponent = ({ children }) => {
  const { hold, load, refresh, setURL, state } = useNavigation()
  const { holdRouteTransition } = useRouteTransition()
  hold.current = holdRouteTransition

  const router = useMemo(
    () => ({
      back: () => window.history.back(),
      push: (href: string, options?: { scroll?: boolean }) => {
        void load(toURL(href), 'push', options?.scroll)
      },
      refresh: () => void refresh(),
      replace: (href: string, options?: { scroll?: boolean }) =>
        load(toURL(href), 'replace', options?.scroll),
      replaceState: (href: string) => setURL(toURL(href)),
    }),
    [load, refresh, setURL],
  )

  const value = useMemo(
    () => ({
      Link,
      params: { segments: segmentsOf(state.pathname) },
      pathname: state.pathname,
      router,
      searchParams: new URLSearchParams(state.search),
    }),
    [router, state.pathname, state.search],
  )

  return <RouterAdapterContext value={value}>{children}</RouterAdapterContext>
}
