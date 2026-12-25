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
import { useMemo } from 'react'

import { useNavGroups } from './useNavGroups.ts'

type Tab = { content?: ReactNode; icon?: ReactNode; label?: string; slug: string }

const baseClass = 'nav'
const collectionsSlug = 'nav'
const defaultTabs: Tab[] = [{ slug: collectionsSlug }]

const Collections = ({ navPreferences }: { navPreferences: any }) => (
  <DefaultNavClient groups={useNavGroups()} navPreferences={navPreferences} />
)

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
  tabs = defaultTabs,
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
  const contents = useMemo(
    () =>
      Object.fromEntries(
        tabs
          .map(({ content, slug }) => [
            slug,
            slug === collectionsSlug ? (
              <>
                {beforeNavLinks}
                <Collections navPreferences={navPreferences} />
                {afterNavLinks}
              </>
            ) : (
              content
            ),
          ])
          .filter(([, content]) => content),
      ),
    [afterNavLinks, beforeNavLinks, navPreferences, tabs],
  )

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
          initialActiveTabID={activeTab ?? tabs[0]!.slug}
          initialTabContents={contents}
          tabs={tabs.map(({ icon, label, slug }) =>
            slug === collectionsSlug
              ? {
                  slug,
                  icon: <AlignJustifiedIcon size={24} />,
                  label: t('general:collections'),
                  lazyLoadable: false,
                }
              : { slug, icon, label: label ?? slug, lazyLoadable: true },
          )}
        />
        <div className={`${baseClass}__controls`}>
          <SettingsMenuButton settingsMenu={settingsMenu} />
        </div>
      </nav>
      {afterNav}
    </NavWrapper>
  )
}
