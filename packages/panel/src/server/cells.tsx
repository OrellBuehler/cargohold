import type { DefaultCellComponentProps } from 'payload'

import { Link, useConfig, useTranslation } from '@payloadcms/ui'

import { RscEntryLexicalCell as LexicalCell } from '../../node_modules/@payloadcms/richtext-lexical/dist/cell/rscEntry.js'

export const LLMInstructionsCell = ({ href, text }: { href?: string; text: string }) => {
  const preview = <span className="llm-instructions-cell">{text}</span>
  return href ? <Link href={href}>{preview}</Link> : preview
}

export const RscEntryLexicalCell = (props: DefaultCellComponentProps) => {
  const { config } = useConfig()
  const { i18n } = useTranslation()
  return (
    <LexicalCell
      {...(props as any)}
      collectionConfig={{ slug: props.collectionSlug }}
      i18n={i18n}
      payload={{ config }}
    />
  )
}
