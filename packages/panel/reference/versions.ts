import { hasDraftsEnabled } from 'payload/shared'
import { createElement, isValidElement } from 'react'
import { LexicalDiffComponent } from '@payloadcms/richtext-lexical/rsc'
import { VersionsView } from '@payloadcms/ui/views/Versions'
import { VersionView } from '@payloadcms/ui/views/Version'
import {
  fetchLatestVersion,
  fetchVersion,
  fetchVersions,
} from '@payloadcms/ui/views/Versions/fetchVersions'

import { diffComponents } from '../../packages/ui/src/views/Version/RenderFieldsToDiff/fields/index.ts'
import { children } from './tree.ts'

const clientReference = Symbol.for('react.client.reference')
const defaults = new Set<any>(Object.values(diffComponents))

const describeDiffs = (versionFields: any[], diffs: Record<string, any> = {}) => {
  for (const { field, fieldByLocale } of versionFields.filter(Boolean)) {
    const byLocale = field ? [[undefined, field]] : Object.entries(fieldByLocale)
    for (const [locale, { CustomComponent, fields, path, rows, schemaPath, tabs }] of byLocale) {
      if (isValidElement<any>(CustomComponent) && !defaults.has(CustomComponent.type)) {
        const { props, type } = CustomComponent as any
        if (type === LexicalDiffComponent) {
          diffs[schemaPath] = createElement(type)
        } else if (type.$$typeof === clientReference) {
          const {
            baseVersionField,
            field,
            fieldPermissions,
            locale,
            nestingLevel,
            parentIsLocalized,
            valueFrom,
            valueTo,
            ...own
          } = props
          diffs[schemaPath] = createElement(type, own)
        } else {
          diffs[schemaPath] ??= {}
          diffs[schemaPath][locale ? `${path}:${locale}` : path] = CustomComponent
        }
      }
      describeDiffs(fields, diffs)
      rows?.forEach((row: any[]) => row && describeDiffs(row, diffs))
      tabs?.forEach((tab: any) => describeDiffs(tab.fields, diffs))
    }
  }
  return diffs
}

const summary = (version: any) =>
  version && {
    id: version.id,
    publishedLocale: version.publishedLocale,
    updatedAt: version.updatedAt,
    version: { _status: version.version._status, updatedAt: version.version.updatedAt },
  }

const latest = async (
  { hasPublishedDoc, initPageResult }: any,
  status: 'draft' | 'published',
  locale: string,
) => {
  const { collectionConfig, docID, globalConfig, req } = initPageResult
  const isWanted =
    status === 'published' ? hasPublishedDoc : hasDraftsEnabled(collectionConfig || globalConfig)
  return isWanted
    ? summary(
        await fetchLatestVersion({
          collectionSlug: collectionConfig?.slug,
          depth: 0,
          globalSlug: globalConfig?.slug,
          locale,
          overrideAccess: false,
          parentID: docID,
          req,
          status,
          user: req.user,
        } as any),
      ) ?? undefined
    : undefined
}

export const describeVersions = async (props: any) => {
  const {
    initPageResult: { req },
    searchParams: { sort },
    versions,
  } = props
  const tree: any = await VersionsView(props)
  const [, main] = children(tree)
  const { data, query } = children(children(main)[0])[0].props
  return {
    currentlyPublishedVersion: await latest(props, 'published', req.locale),
    data: { ...data, docs: data.docs.map(summary) },
    inDrawer: versions?.useVersionDrawerCreatedAtCell || undefined,
    latestDraftVersion: await latest(props, 'draft', req.locale),
    limit: query.limit,
    sort,
  }
}

export const describeVersion = async (props: any) => {
  const { initPageResult } = props
  const { collectionConfig, docID, globalConfig, req } = initPageResult
  const { RenderedDiff, selectedLocales, versionFromID, versionToID } = ((await VersionView(props)) as any)
    .props
  const shared = {
    collectionSlug: collectionConfig?.slug,
    globalSlug: globalConfig?.slug,
    locale: 'all',
    overrideAccess: false,
    req,
    user: req.user,
  } as any
  const versionTo: any = await fetchVersion({ ...shared, depth: 1, id: versionToID })
  const previous = async (...where: object[]) => {
    const found = await fetchVersions({
      ...shared,
      depth: 0,
      draft: true,
      limit: 1,
      parentID: docID,
      sort: '-updatedAt',
      where: { and: [{ updatedAt: { less_than: versionTo.updatedAt } }, ...where] },
    })
    return summary(found?.docs[0])
  }
  const customDiffs = describeDiffs(RenderedDiff.props.versionFields)
  return {
    currentlyPublishedVersion: await latest(props, 'published', req.locale),
    customDiffs: Object.keys(customDiffs).length ? customDiffs : undefined,
    latestDraftVersion: await latest(props, 'draft', 'all'),
    previousPublishedVersion: hasDraftsEnabled(collectionConfig || globalConfig)
      ? await previous({ 'version._status': { equals: 'published' } })
      : undefined,
    previousVersion: await previous(),
    selectedLocales,
    versionFrom:
      versionFromID && (await fetchVersion({ ...shared, depth: 1, id: versionFromID })),
    versionTo,
  }
}
