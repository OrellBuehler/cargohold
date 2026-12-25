import {
  CollectionIconProvider,
  HydrateAuthProvider,
  PageConfigProvider,
  PageLocaleProvider,
  RootProviders,
} from '@payloadcms/ui'
import { Fragment } from 'react'

import { type PageView, serverFunction } from './api.ts'
import { Head } from './head.tsx'
import { Navigator, RouterAdapter, type State } from './router.tsx'
import { Children, ChildrenContext } from './server/Children.tsx'
import { DefaultTemplate, MinimalTemplate } from './server/index.ts'

const Page = ({ page, pathname }: { page: PageView; pathname: string }) => {
  const view = <Fragment key={pathname}>{page.view}</Fragment>
  const content = (
    <PageConfigProvider config={page.clientConfig}>
      {page.permissions && <HydrateAuthProvider permissions={page.permissions} />}
      <PageLocaleProvider locale={page.locale}>
        {page.templateType === 'default' ? (
          <DefaultTemplate {...page.templateProps} page={page} viewKey={pathname}>
            {view}
          </DefaultTemplate>
        ) : page.templateType === 'minimal' ? (
          <MinimalTemplate className={page.templateClassName}>{view}</MinimalTemplate>
        ) : (
          view
        )}
      </PageLocaleProvider>
    </PageConfigProvider>
  )
  return page.collectionIcons ? (
    <CollectionIconProvider icons={page.collectionIcons}>{content}</CollectionIconProvider>
  ) : (
    content
  )
}

const Layout = ({ layout, page, pathname }: State) => (
  <RootProviders
    data={layout as any}
    RouterAdapter={RouterAdapter}
    serverFunction={serverFunction}
  >
    <ChildrenContext
      value={
        <>
          <Head layout={layout} meta={page.meta} />
          <Page page={page} pathname={pathname} />
        </>
      }
    >
      {layout.providers ?? <Children />}
    </ChildrenContext>
  </RootProviders>
)

export const App = ({ initial }: { initial: State }) => (
  <Navigator initial={initial}>{(state) => <Layout {...state} />}</Navigator>
)
