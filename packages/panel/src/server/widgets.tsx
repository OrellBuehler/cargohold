import {
  ActivityWidgetClient,
  CollectionCardsClient,
  UploadDropzoneWidgetClient,
  useAuth,
  useConfig,
  useEntityVisibility,
  useTranslation,
} from '@payloadcms/ui'
import { formatRelativeDate, getRelativeTimeFormat } from '@payloadcms/ui/utilities/formatRelativeDate'
import { WidgetCard, WidgetList } from '../../node_modules/@payloadcms/ui/dist/widgets/WidgetCard/index.js'
import { formatAdminURL, PREFERENCE_KEYS } from 'payload/shared'
import { useMemo } from 'react'

import { withDateLabels } from '../dates.ts'
import { useNavGroups } from './useNavGroups.ts'

export const WelcomeWidget = ({ displayName }: { displayName?: string }) => {
  const { t } = useTranslation()
  return (
    <section className="welcome-widget">
      <h1 className="welcome-widget__heading">
        {t('general:welcome')}
        {displayName ? `, ${displayName}` : ''}
      </h1>
    </section>
  )
}

export const CollectionCards = ({ globalData = [] }: { globalData?: any[] }) => {
  const { config } = useConfig()
  const { permissions, user } = useAuth()
  const navGroups = useNavGroups()
  if (!user) {
    return null
  }
  return (
    <CollectionCardsClient
      adminRoute={config.routes.admin}
      globalData={globalData}
      navGroups={navGroups}
      permissions={permissions!}
      userId={user.id}
    />
  )
}

export const ActivityWidget = ({
  excludedCollections,
  initialPages,
}: {
  excludedCollections?: string[]
  initialPages: any
}) => {
  const { config } = useConfig()
  const { i18n, t } = useTranslation()
  const pages = useMemo(
    () =>
      initialPages && {
        pinned: withDateLabels(initialPages.pinned, i18n.language),
        recents: withDateLabels(initialPages.recents, i18n.language),
      },
    [i18n.language, initialPages],
  )
  return (
    <ActivityWidgetClient
      excludedCollections={excludedCollections}
      initialPages={pages}
      labels={{
        addPin: t('general:selectLabel', { label: t('general:documents') }),
        loadError: t('error:unknown'),
        loading: t('general:loading'),
        next: t('general:next'),
        pagination: t('dashboard:widgetPagination'),
        pinned: t('dashboard:widgetPinned'),
        pinnedEmpty: t('dashboard:widgetPinnedEmpty'),
        pinnedEmptyDescription: t('dashboard:widgetPinnedEmptyDescription'),
        pinnedSaveError: t('dashboard:widgetPinnedSaveError'),
        previous: t('general:previous'),
        recents: t('dashboard:widgetRecentlyViewedTitle'),
        recentsEmpty: t('dashboard:widgetRecentlyViewedEmpty'),
        recentsEmptyDescription: t('dashboard:widgetRecentlyViewedEmptyDescription'),
        removePin: t('dashboard:widgetRemovePin'),
        retry: t('general:retry'),
        title: t('dashboard:widgetRecentsAndPinned'),
      }}
      pinnableCollections={useNavGroups()
        .flatMap(({ entities }) => entities)
        .filter(({ type }) => type === 'collections')
        .map(({ slug }) => slug)}
      pinsURL={formatAdminURL({
        apiRoute: config.routes.api,
        path: `/payload-preferences/${PREFERENCE_KEYS.PINNED_DOCUMENTS}`,
        serverURL: config.serverURL,
      })}
    />
  )
}

export const UploadDropzoneWidget = ({
  excludedCollections = [],
}: {
  excludedCollections?: string[]
}) => {
  const { config } = useConfig()
  const { permissions } = useAuth()
  const { t } = useTranslation()
  const { visibleEntities } = useEntityVisibility()
  const selected = config.collections.filter(
    ({ slug, upload }) =>
      upload &&
      upload.bulkUpload !== false &&
      visibleEntities.collections.includes(slug) &&
      !excludedCollections.includes(slug),
  )
  const permitted = selected.filter(({ slug }) => permissions?.collections?.[slug]?.create)
  return (
    <section aria-label={t('dashboard:widgetUploadFiles')} className="card upload-dropzone-widget">
      {permitted.length ? (
        <UploadDropzoneWidgetClient
          collections={permitted.map(({ slug, upload }) => ({ slug, mimeTypes: upload.mimeTypes }))}
        />
      ) : (
        <p className="upload-dropzone-widget__message">
          {t(selected.length ? 'error:notAllowedToPerformAction' : 'dashboard:widgetCollectionRequired')}
        </p>
      )}
    </section>
  )
}

const SortValue = ({ value }: { value: unknown }) => {
  const { i18n, t } = useTranslation()
  if (typeof value === 'string' && /^\d{4}-\d{2}-\d{2}/.test(value) && !isNaN(Date.parse(value))) {
    const relativeTimeFormat = getRelativeTimeFormat(i18n.language)
    return <time dateTime={value}>{formatRelativeDate({ relativeTimeFormat, value })}</time>
  }
  if (typeof value === 'number') {
    return value.toLocaleString(i18n.language)
  }
  return typeof value === 'boolean' ? t(value ? 'general:true' : 'general:false') : String(value)
}

export const CollectionQueryWidget = ({
  collectionSlug,
  errors,
  items = [],
  title,
}: {
  collectionSlug?: string
  errors?: string[]
  items?: { id: number | string; label: string; value?: unknown }[]
  title: string
}) => {
  const { config } = useConfig()
  const { t } = useTranslation()
  if (errors) {
    return (
      <WidgetCard className="collection-query-widget collection-query-widget--error" title={title}>
        <div className="collection-query-widget__error">
          <p className="collection-query-widget__error-title">
            {t('dashboard:widgetConfigurationError')}
          </p>
          <ul className="collection-query-widget__error-list">
            {errors.map((error) => (
              <li key={error}>{error}</li>
            ))}
          </ul>
        </div>
      </WidgetCard>
    )
  }
  return (
    <WidgetCard className="collection-query-widget" title={title}>
      <WidgetList
        emptyMessage={t('general:noResultsFound')}
        items={items.map(({ id, label, value }) => ({
          href: formatAdminURL({
            adminRoute: config.routes.admin,
            path: `/collections/${collectionSlug}/${id}`,
          }),
          key: String(id),
          main: <span className="widget-card__row-title">{label}</span>,
          meta: value === undefined || value === null || value === '' ? null : <SortValue value={value} />,
        }))}
      />
    </WidgetCard>
  )
}
