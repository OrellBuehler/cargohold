import type { PaginatedDocs, TypeWithVersion } from 'payload'

import { getTranslation } from '@payloadcms/translations'
import {
  DefaultVersionView,
  ListQueryProvider,
  SetDocumentStepNav,
  useAuth,
  useConfig,
  useDocumentInfo,
  useLocale,
  useSearchParams,
  useTranslation,
  VersionDrawerCreatedAtCell,
  VersionFileComparison,
  VersionPillLabel,
  VersionsViewClient,
} from '@payloadcms/ui'
import { formatDate } from '@payloadcms/ui/shared'
import { formatAdminURL } from 'payload/shared'
import { useMemo } from 'react'

import { getFileComparison } from '../../node_modules/@payloadcms/ui/dist/views/Version/FileComparison/getFileComparison.js'
import { buildVersionColumns } from '../../node_modules/@payloadcms/ui/dist/views/Versions/buildColumns.js'
import { getVersionLabel } from '../../node_modules/@payloadcms/ui/dist/views/Versions/VersionPillLabel/getVersionLabel.js'
import { type CustomDiffs, FieldsDiff } from './diff.tsx'

type Version = TypeWithVersion<any>

const useEntity = () => {
  const { collectionSlug, globalSlug, id, isTrashed } = useDocumentInfo()
  const { getEntityConfig } = useConfig()
  const collectionConfig: any = collectionSlug && getEntityConfig({ collectionSlug })
  const globalConfig: any = globalSlug && getEntityConfig({ globalSlug })
  return { collectionConfig, collectionSlug, globalConfig, globalSlug, id, isTrashed }
}

export const VersionsView = ({
  currentlyPublishedVersion,
  data,
  inDrawer,
  latestDraftVersion,
  limit,
  sort,
}: {
  currentlyPublishedVersion?: Version
  data: PaginatedDocs<Version>
  inDrawer?: boolean
  latestDraftVersion?: Version
  limit?: number
  sort?: string
}) => {
  const { collectionConfig, collectionSlug, globalConfig, globalSlug, id, isTrashed } = useEntity()
  const { config } = useConfig()
  const { i18n } = useTranslation()
  const pagination = collectionConfig?.admin?.pagination

  const columns = useMemo(
    () =>
      buildVersionColumns({
        collectionConfig,
        CreatedAtCellOverride: inDrawer ? VersionDrawerCreatedAtCell : undefined,
        currentlyPublishedVersion,
        docID: id,
        docs: data.docs,
        globalConfig,
        i18n: i18n as any,
        isTrashed,
        latestDraftVersion,
      }),
    [
      collectionConfig,
      currentlyPublishedVersion,
      data,
      globalConfig,
      i18n,
      id,
      inDrawer,
      isTrashed,
      latestDraftVersion,
    ],
  )
  const query = useMemo(() => ({ limit, sort }), [limit, sort])

  return (
    <>
      <SetDocumentStepNav
        collectionSlug={collectionSlug}
        globalSlug={globalSlug}
        id={id}
        isTrashed={isTrashed}
        pluralLabel={collectionConfig?.labels?.plural ?? globalConfig?.label}
        useAsTitle={collectionConfig?.admin?.useAsTitle || globalSlug}
        view={i18n.t('version:versions')}
      />
      <main className="versions">
        <div className="versions__wrap">
          <ListQueryProvider
            data={data}
            modifySearchParams
            orderableFieldName={collectionConfig?.orderable === true ? '_order' : undefined}
            query={query}
          >
            <VersionsViewClient
              baseClass="versions"
              columns={columns}
              fetchURL={formatAdminURL({
                apiRoute: config.routes.api,
                path: `/${collectionSlug ?? globalSlug}/versions`,
              })}
              paginationLimits={pagination?.limits}
            />
          </ListQueryProvider>
        </div>
      </main>
    </>
  )
}

export const VersionView = ({
  currentlyPublishedVersion,
  customDiffs,
  latestDraftVersion,
  previousPublishedVersion,
  previousVersion,
  selectedLocales,
  versionFrom,
  versionTo,
}: {
  currentlyPublishedVersion?: Version
  customDiffs?: CustomDiffs
  latestDraftVersion?: Version
  previousPublishedVersion?: Version
  previousVersion?: Version
  selectedLocales: string[]
  versionFrom?: Version
  versionTo: Version
}) => {
  const { collectionConfig, collectionSlug, globalSlug } = useEntity()
  const { config } = useConfig()
  const { permissions } = useAuth()
  const { i18n, t } = useTranslation()
  const currentLocale = useLocale()?.code
  const modifiedOnly = useSearchParams().get('modifiedOnly') !== 'false'
  const docPermissions = collectionSlug
    ? permissions?.collections?.[collectionSlug]
    : permissions?.globals?.[globalSlug!]
  const shared = { currentlyPublishedVersion, latestDraftVersion }

  const options = useMemo(() => {
    const isDraftOutdated =
      currentlyPublishedVersion &&
      latestDraftVersion &&
      currentlyPublishedVersion.updatedAt > latestDraftVersion.updatedAt
    const candidates: { doc?: Version; label?: string }[] = [
      { doc: previousVersion, label: t('version:previousVersion') },
      { doc: isDraftOutdated ? undefined : latestDraftVersion },
      { doc: currentlyPublishedVersion },
      {
        doc:
          currentlyPublishedVersion?.id === previousPublishedVersion?.id
            ? undefined
            : previousPublishedVersion,
        label: t('version:previouslyPublished'),
      },
    ]
    if (!candidates.some(({ doc }) => doc?.id === versionFrom?.id)) {
      candidates.push({ doc: versionFrom, label: t('version:specificVersion') })
    }
    const versions = Map.groupBy(
      candidates
        .filter(({ doc }) => doc && (doc.id !== versionTo.id || versionFrom?.id === versionTo.id))
        .sort((a, b) => Date.parse(b.doc!.updatedAt) - Date.parse(a.doc!.updatedAt)),
      ({ doc }) => doc!.id,
    )
    const { localization } = config
    return [...versions.values()].map((entries) => {
      const [label, ...others] = entries.map(
        ({ doc, label }) =>
          label ??
          getVersionLabel({ ...shared, currentLocale, t: t as any, version: doc as any }).label,
      )
      const { doc, label: labelOverride } = entries[0]!
      const labelSuffix = others.length ? ` (${others.join(', ')})` : ''
      const publishedCode = [(doc as any).publishedLocale].flat()[0]
      const publishedLocale =
        localization && localization.locales.find(({ code }) => code === publishedCode)
      return {
        label: (
          <VersionPillLabel
            {...shared}
            doc={doc as any}
            key={doc!.id}
            labelFirst
            labelOverride={labelOverride}
            labelStyle="text"
            labelSuffix={labelSuffix}
          />
        ),
        plainTextLabel: `${label}${labelSuffix}`,
        publishedLocaleLabel: publishedLocale ? getTranslation(publishedLocale.label, i18n) : '',
        updatedAt: doc!.updatedAt,
        value: String(doc!.id),
      }
    })
  }, [
    config,
    currentLocale,
    currentlyPublishedVersion,
    i18n,
    latestDraftVersion,
    previousPublishedVersion,
    previousVersion,
    t,
    versionFrom,
    versionTo,
  ])

  const comparison =
    collectionConfig?.upload &&
    getFileComparison({
      modifiedOnly,
      versionFromData: versionFrom?.version,
      versionToData: versionTo.version,
    })

  return (
    <DefaultVersionView
      canUpdate={!!docPermissions?.update}
      FileComparison={
        comparison && (
          <VersionFileComparison
            comparison={comparison}
            showPreview={collectionConfig.upload.displayPreview ?? true}
          />
        )
      }
      modifiedOnly={modifiedOnly}
      RenderedDiff={
        <FieldsDiff
          collectionSlug={collectionSlug}
          customDiffs={customDiffs}
          fieldsPermissions={docPermissions?.fields as any}
          globalSlug={globalSlug}
          modifiedOnly={modifiedOnly}
          selectedLocales={selectedLocales}
          versionFrom={versionFrom}
          versionTo={versionTo}
        />
      }
      selectedLocales={selectedLocales}
      versionFromCreatedAt={versionFrom?.createdAt}
      versionFromID={versionFrom?.id}
      versionFromOptions={options}
      versionToCreatedAt={versionTo.createdAt}
      versionToCreatedAtFormatted={
        versionTo.updatedAt
          ? formatDate({ date: versionTo.updatedAt, i18n, pattern: config.admin.dateFormat })
          : ''
      }
      VersionToCreatedAtLabel={
        <VersionPillLabel
          {...shared}
          doc={versionTo as any}
          labelFirst
          labelStyle="pill"
        />
      }
      versionToID={versionTo.id}
    />
  )
}
