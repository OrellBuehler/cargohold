import type { ReactNode } from 'react'

import {
  AlignJustifiedIcon,
  DefaultNavClient,
  NavSidebarToggle,
  NavWrapper,
  SettingsMenuButton,
  SidebarTabsClient,
  UserMenu,
  useTranslation,
} from '@payloadcms/ui'

import { useNavGroups } from './useNavGroups.ts'

type Tab = { content?: ReactNode; icon?: ReactNode; label?: string; slug: string }

const baseClass = 'nav'
const collectionsSlug = 'nav'

export const DefaultNav = ({
  activeTab,
  afterNav,
  afterNavLinks,
  beforeNav,
  beforeNavLinks,
  CustomAvatar,
  CustomLogoutButton,
  navPreferences,
  settingsItemGroups,
  settingsMenu = [],
  tabs = [{ slug: collectionsSlug }],
}: {
  activeTab?: string
  afterNav?: ReactNode
  afterNavLinks?: ReactNode
  beforeNav?: ReactNode
  beforeNavLinks?: ReactNode
  CustomAvatar?: ReactNode
  CustomLogoutButton?: ReactNode
  navPreferences: any
  settingsItemGroups?: any[]
  settingsMenu?: ReactNode[]
  tabs?: Tab[]
}) => {
  const { t } = useTranslation()
  const collections: Tab = {
    content: (
      <>
        {beforeNavLinks}
        <DefaultNavClient groups={useNavGroups()} navPreferences={navPreferences} />
        {afterNavLinks}
      </>
    ),
    icon: <AlignJustifiedIcon size={24} />,
    label: t('general:collections'),
    slug: collectionsSlug,
  }
  const allTabs = tabs.map((tab) => (tab.slug === collectionsSlug ? collections : tab))

  return (
    <NavWrapper
      baseClass={baseClass}
      header={
        <div className={`${baseClass}__header`}>
          <UserMenu
            CustomAvatar={CustomAvatar}
            CustomLogoutButton={CustomLogoutButton}
            settingsItemGroups={settingsItemGroups}
            showTitle
          />
          <NavSidebarToggle baseClass={baseClass} />
        </div>
      }
    >
      {beforeNav}
      <nav className={`${baseClass}__wrap`}>
        <SidebarTabsClient
          baseClass="sidebar-tabs"
          initialActiveTabID={activeTab ?? allTabs[0]!.slug}
          initialTabContents={Object.fromEntries(
            allTabs.filter(({ content }) => content).map(({ content, slug }) => [slug, content]),
          )}
          tabs={allTabs.map((tab) => ({
            slug: tab.slug,
            icon: tab.icon,
            label: tab.label ?? tab.slug,
            lazyLoadable: tab !== collections,
          }))}
        />
        <div className={`${baseClass}__controls`}>
          <SettingsMenuButton settingsMenu={settingsMenu} />
        </div>
      </nav>
      {afterNav}
    </NavWrapper>
  )
}
