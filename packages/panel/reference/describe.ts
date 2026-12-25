import {
  ActionsProvider,
  DefaultListView,
  DefaultTemplateWrapper,
  HierarchyListView,
} from '@payloadcms/ui'
import { LexicalDiffComponent, RscEntryLexicalCell } from '@payloadcms/richtext-lexical/rsc'
import {
  ActivityWidget,
  CollectionCards,
  CollectionQueryWidget,
  DefaultNav,
  DefaultTemplate,
  DocumentHeader,
  LLMInstructionsCell,
  UploadDropzoneWidget,
  WelcomeWidget,
} from '@payloadcms/ui/rsc'
import { getGlobalData } from '@payloadcms/ui/shared'
import { TrashView } from '@payloadcms/ui/views/CollectionTrash'
import { CreateFirstUserView } from '@payloadcms/ui/views/CreateFirstUser'
import { DefaultDashboard } from '@payloadcms/ui/views/Dashboard'
import { ForgotPasswordView } from '@payloadcms/ui/views/ForgotPassword'
import { HierarchyView } from '@payloadcms/ui/views/Hierarchy'
import { ListView } from '@payloadcms/ui/views/List'
import { LoginView } from '@payloadcms/ui/views/Login'
import { LogoutView } from '@payloadcms/ui/views/Logout'
import { ResetPassword } from '@payloadcms/ui/views/ResetPassword'
import { UnauthorizedView, UnauthorizedViewWithGutter } from '@payloadcms/ui/views/Unauthorized'
import { Verify } from '@payloadcms/ui/views/Verify'
import { VersionView } from '@payloadcms/ui/views/Version'
import { VersionsView } from '@payloadcms/ui/views/Versions'
import { Fragment } from 'react'

import { DocumentTabs } from '../../packages/ui/src/elements/DocumentHeader/Tabs/index.tsx'
import { DefaultDocumentTab } from '../../packages/ui/src/elements/DocumentHeader/Tabs/Tab/index.tsx'
import { Logo } from '../../packages/ui/src/elements/Logo/index.tsx'
import { SidebarTabs } from '../../packages/ui/src/elements/Nav/SidebarTabs/index.tsx'
import { PayloadLogo } from '../../packages/ui/src/graphics/Logo/index.tsx'
import { Settings } from '../../packages/ui/src/views/Account/Settings/index.tsx'
import { ModularDashboard } from '../../packages/ui/src/views/Dashboard/Default/ModularDashboard/index.tsx'
import { getWelcomeDisplay } from '../../packages/ui/src/widgets/Welcome/getWelcomeDisplay.ts'
import { tables } from './table.ts'
import { children, find } from './tree.ts'
import { describeVersion, describeVersions } from './versions.ts'

type Describe = (props: any) => any

export const Children = () => null

export const RenderedList = ({ tree }: { tree: any }) => tree

const clientReference = Symbol.for('react.client.reference')

const orUndefined = (list?: any[]) => (list?.length ? list : undefined)

const describeNav: Describe = async (props) => {
  const { children: content } = (await DefaultNav(props) as any).props
  const [beforeNav, nav, afterNav] = content
  const [sidebar, controls] = children(nav)
  const { initialActiveTabID, initialTabContents, tabs } = (SidebarTabs(sidebar.props) as any).props
  const [beforeNavLinks, links, afterNavLinks] = children(initialTabContents.nav)
  return {
    activeTab: initialActiveTabID === 'nav' ? undefined : initialActiveTabID,
    afterNav,
    afterNavLinks,
    beforeNav,
    beforeNavLinks,
    CustomAvatar: props.CustomAvatar,
    CustomLogoutButton: props.CustomLogoutButton,
    navPreferences: links.props.navPreferences,
    settingsItemGroups: orUndefined(props.settingsItemGroups),
    settingsMenu: orUndefined(children(controls)[0].props.settingsMenu),
    tabs:
      tabs.length === 1
        ? undefined
        : tabs.map(({ icon, label, slug }: any) =>
            slug === 'nav' ? { slug } : { content: initialTabContents[slug], icon, label, slug },
          ),
  }
}

const describeTab = (item: any) => {
  if (item?.type !== 'li' || children(item)[0]?.type !== DefaultDocumentTab) {
    return item
  }
  const { ariaLabel, children: content, href, isActive, newTab } = (
    DefaultDocumentTab(children(item)[0].props) as any
  ).props
  const [label, pill] = children(content)
  return { ariaLabel, href, isActive: isActive || undefined, label, newTab, Pill: pill && children(pill)[1] }
}

const describeHeader: Describe = (props) => {
  const list = props.hideTabs ? undefined : find(DocumentTabs(props), 'ul')
  return {
    AfterHeader: props.AfterHeader,
    tabs: list && children(list).filter(Boolean).map(describeTab),
  }
}

const describeDashboard: Describe = async (props) => {
  const [beforeDashboard, , afterDashboard] = children(DefaultDashboard(props))
  const [client] = children(await ModularDashboard(props))
  return { afterDashboard, beforeDashboard, layout: client.props.clientLayout, widgets: client.props.widgets }
}

const describeCollectionQuery: Describe = async (props) => {
  const { children: list, errors, title } = (await CollectionQueryWidget(props) as any).props
  return {
    collectionSlug: props.widgetData?.relatedCollection,
    errors,
    items: list?.props.items.map(({ key, main, meta }: any) => ({
      id: key,
      label: main.props.children,
      value: meta?.props?.dateTime ?? meta,
    })),
    title,
  }
}

const describeLogo = (props: any) => {
  const logo = Logo(props) as any
  return logo.type === PayloadLogo ? undefined : logo
}

const describeLogin: Describe = (props) => {
  const [brand, beforeLogin, form, afterLogin] = LoginView(props).props.children
  const { searchParams, ...prefill } = form?.props ?? {}
  return { afterLogin, beforeLogin, Logo: describeLogo(children(brand)[0].props), ...prefill }
}

const describeVerify: Describe = async (props) => {
  const [brand, result] = ((await Verify(props)) as any).props.children
  return {
    error: result.type === 'h2' ? result.props.children : undefined,
    Logo: describeLogo(children(brand)[0].props),
  }
}

const describeList = (tree: any) => {
  if (!tree) {
    return null
  }
  const [, { props: hydrated }, content] = children(tree)
  const [hierarchy, view] =
    content.type === Fragment ? children(content) : [undefined, children(content)[0]]
  if (view.type.$$typeof !== clientReference) {
    return tree
  }
  const { baseFilter, collectionSlug, data, modifySearchParams, query, tableData, ...provider } = (
    hierarchy ?? content
  ).props
  const { columnState, groupedData, hasCreatePermission, listPreferences, newDocumentURL, Table, ...props } =
    view.props
  const { heading, ...table } = tables.get(columnState ?? []) ?? {}
  const groupTables = [Table].flat().filter(Boolean).map((table) => tables.get(table))
  return {
    ...props,
    ...table,
    baseFilter,
    collectionSlug,
    Component: [DefaultListView, HierarchyListView].includes(view.type) ? undefined : view.type,
    customCells: groupedData ? undefined : table.customCells,
    data: data ?? tableData,
    groups: groupedData?.map(({ data, value }: any, index: number) => ({
      customCells: groupTables[index].customCells,
      data,
      heading: groupTables[index].heading,
      value,
    })),
    hierarchy: hierarchy && provider,
    isInDrawer: (!hierarchy && !modifySearchParams) || undefined,
    preferences: hydrated.preferences,
    query,
  }
}

export const describe = new Map<Function, { describe: Describe; name: string }>(
  (
    [
      [Children, () => ({})],
      [Settings, ({ languageOptions }) => ({ languageOptions }), 'AccountSettings'],
      [CreateFirstUserView, async (props) => children(await CreateFirstUserView(props))[1].props],
      [ForgotPasswordView, () => ({})],
      [LoginView, describeLogin],
      [LogoutView, (props: any) => {
        const { inactivity, user } = children(LogoutView(props))[0].props
        return { inactivity, user: user ?? undefined }
      }],
      [ResetPassword, ({ params: { segments } }) => ({ token: segments[1] })],
      [UnauthorizedView, () => ({})],
      [UnauthorizedViewWithGutter, () => ({ withGutter: true }), 'UnauthorizedView'],
      [Verify, describeVerify],
      [VersionsView, describeVersions],
      [VersionView, describeVersion],
      [ActivityWidget, async (props) => {
        const { excludedCollections, initialPages } = ((await ActivityWidget(props)) as any)?.props ?? {}
        return initialPages ? { excludedCollections, initialPages } : null
      }],
      [CollectionCards, async ({ req }) => ({
        globalData: orUndefined((await getGlobalData(req)).filter(({ data }) => data._isLocked)),
      })],
      [CollectionQueryWidget, describeCollectionQuery],
      [DefaultDashboard, describeDashboard],
      [DefaultNav, describeNav],
      [DocumentHeader, describeHeader],
      [HierarchyView, async (props) => describeList(await HierarchyView(props)), 'ListView'],
      [LexicalDiffComponent, () => ({})],
      [ListView, async (props) => describeList(await ListView(props))],
      [LLMInstructionsCell, (props) => {
        const { props: rendered } = LLMInstructionsCell(props)
        return { href: rendered.href, text: rendered.children?.props?.children ?? rendered.children }
      }],
      [RenderedList, ({ tree }) => describeList(tree), 'ListView'],
      [RscEntryLexicalCell, () => ({})],
      [TrashView, async (props) => describeList(await TrashView(props)), 'ListView'],
      [UploadDropzoneWidget, ({ widgetData }) => ({
        excludedCollections: orUndefined(widgetData?.excludedCollections),
      })],
      [WelcomeWidget, ({ req: { payload }, user }) => ({
        displayName: getWelcomeDisplay({
          useAsTitle: payload.collections[payload.config.admin.user].config.admin.useAsTitle,
          user,
        }),
      })],
    ] as [Function, Describe, string?][]
  ).map(([component, describe, name = component.name]) => [component, { describe, name }]),
)

export const describeTemplate = async (props: any): Promise<Record<string, any>> => {
  const actions = find(DefaultTemplate(props), ActionsProvider)
  const [header, content] = children(actions)
  const wrapper = find(content, DefaultTemplateWrapper)
  return {
    className: wrapper.props.className,
    header,
    nav: children(wrapper)[0],
    viewActions: Object.values(actions.props.Actions),
  }
}
