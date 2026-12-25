import type { ClientFieldSchemaMap, FieldDiffClientProps, SanitizedFieldsPermissions } from 'payload'
import type { ReactElement, ReactNode } from 'react'

import { useConfig, useTranslation } from '@payloadcms/ui'
import { formatAdminURL } from 'payload/shared'
import { cloneElement, createContext, isValidElement, use, useEffect, useMemo, useState } from 'react'

import { LexicalDiffComponent as LexicalDiff } from '../../node_modules/@payloadcms/richtext-lexical/dist/field/Diff/index.js'
import { traverseFields } from '../../node_modules/@payloadcms/ui/dist/utilities/buildClientFieldSchemaMap/traverseFields.js'
import { Relationship } from '../../node_modules/@payloadcms/ui/dist/views/Version/RenderFieldsToDiff/fields/Relationship/index.js'
import { Upload } from '../../node_modules/@payloadcms/ui/dist/views/Version/RenderFieldsToDiff/fields/Upload/index.js'
import { RenderDiff } from '../../node_modules/@payloadcms/ui/dist/views/Version/RenderFieldsToDiff/index.js'
import { copyBlock, copyFields } from './fields.ts'

export type CustomDiffs = Record<string, ReactElement<any> | Record<string, ReactNode>>

const CustomDiffsContext = createContext<CustomDiffs>({})

const useRequest = (blocks: Record<string, any> = {}): any => {
  const { config } = useConfig()
  const { i18n, t } = useTranslation()
  return useMemo(() => {
    const load = async (collection: string, id: number | string, query: Record<string, string>) => {
      const url = formatAdminURL({
        apiRoute: config.routes.api,
        path: `/${collection}/${id}?${new URLSearchParams(query)}`,
      })
      const response = await fetch(url, { credentials: 'include' })
      return response.ok ? response.json() : null
    }
    return {
      i18n,
      payload: {
        blocks,
        collections: Object.fromEntries(
          config.collections.map((collection) => [collection.slug, { config: collection }]),
        ),
        config,
        findByID: ({ collection, id, locale, select }: any) =>
          load(collection, id, {
            depth: '0',
            ...(locale && { locale }),
            ...Object.fromEntries(Object.keys(select).map((name) => [`select[${name}]`, 'true'])),
          }),
        importMap: {},
      },
      populate: ({ collectionSlug, id }: any) => load(collectionSlug, id, { depth: '0' }),
      t,
    }
  }, [blocks, config, i18n, t])
}

const drawnLater = (draw: (props: any) => Promise<ReactNode>) => (props: any) => {
  const { locale, req, valueFrom, valueTo } = props
  const [content, setContent] = useState<ReactNode>(null)
  useEffect(() => {
    let isCurrent = true
    void draw(props).then((drawn) => isCurrent && setContent(drawn))
    return () => {
      isCurrent = false
    }
  }, [locale, req, valueFrom, valueTo])
  return content
}

const contentOf = (Component: any) =>
  drawnLater((props) => {
    const element = Component(props)
    return element.type(element.props)
  })

const customDiffComponents: any = {
  relationship: contentOf(Relationship),
  upload: contentOf(Upload),
}

const RichTextDiff = drawnLater(LexicalDiff as any)

export const LexicalDiffComponent = (props: FieldDiffClientProps) => {
  const req = useRequest()
  return <RichTextDiff {...props} i18n={req.i18n} req={req} />
}

const CustomDiff = ({ clientField, i18n, req, selectedLocales, ...props }: any) => {
  const { path, schemaPath } = props.baseVersionField
  const diff = use(CustomDiffsContext)[schemaPath]
  return isValidElement<any>(diff)
    ? cloneElement(diff, { ...props, field: clientField, ...diff.props })
    : (diff as Record<string, ReactNode>)[props.locale ? `${path}:${props.locale}` : path]
}

const editorOf = ({ type }: { type: string }) => (type === 'richText' ? { editor: {} } : {})

export const FieldsDiff = ({
  collectionSlug,
  customDiffs = {},
  fieldsPermissions,
  globalSlug,
  modifiedOnly,
  selectedLocales,
  versionFrom,
  versionTo,
}: {
  collectionSlug?: string
  customDiffs?: CustomDiffs
  fieldsPermissions: SanitizedFieldsPermissions
  globalSlug?: string
  modifiedOnly: boolean
  selectedLocales: string[]
  versionFrom?: any
  versionTo: any
}) => {
  const { config, getEntityConfig } = useConfig()
  const { blocks, clientSchemaMap, fields } = useMemo(() => {
    const entity = getEntityConfig({ collectionSlug, globalSlug } as any)!
    const fields = copyFields(entity.fields, editorOf)
    const blocks = Object.fromEntries(
      Object.entries(config.blocksMap ?? {}).map(([slug, block]) => [slug, copyBlock(block, editorOf)]),
    )
    const clientSchemaMap: ClientFieldSchemaMap = new Map()
    traverseFields({
      clientSchemaMap,
      config: { ...config, blocksMap: blocks },
      fields,
      i18n: undefined as any,
      parentIndexPath: '',
      parentSchemaPath: entity.slug,
      payload: undefined as any,
      schemaMap: new Map(),
    })
    for (const schemaPath of Object.keys(customDiffs)) {
      const field: any = clientSchemaMap.get(`${entity.slug}.${schemaPath}`)
      field.admin = { ...field.admin, components: { Diff: CustomDiff } }
    }
    return { blocks, clientSchemaMap, fields }
  }, [collectionSlug, config, customDiffs, getEntityConfig, globalSlug])
  const req = useRequest(blocks)

  const diff = useMemo(
    () =>
      RenderDiff({
        clientSchemaMap,
        customDiffComponents,
        entitySlug: (collectionSlug ?? globalSlug)!,
        fields,
        fieldsPermissions,
        i18n: req.i18n,
        modifiedOnly,
        parentIndexPath: '',
        parentIsLocalized: false,
        parentPath: '',
        parentSchemaPath: '',
        req,
        selectedLocales,
        versionFromSiblingData: { ...versionFrom?.version, updatedAt: versionFrom?.updatedAt },
        versionToSiblingData: { ...versionTo.version, updatedAt: versionTo.updatedAt },
      }),
    [
      clientSchemaMap,
      collectionSlug,
      fields,
      fieldsPermissions,
      globalSlug,
      modifiedOnly,
      req,
      selectedLocales,
      versionFrom,
      versionTo,
    ],
  )

  return <CustomDiffsContext value={customDiffs}>{diff}</CustomDiffsContext>
}
