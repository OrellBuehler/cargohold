import {
  ActionsProvider,
  AppHeader,
  BulkUploadProvider,
  CommandPalette,
  DefaultTemplateWrapper,
  EntityVisibilityProvider,
} from '@payloadcms/ui'
import type { ReactNode } from 'react'

import type { PageView } from '../api.ts'

const baseClass = 'template-default'

export const DefaultTemplate = ({
  children,
  className,
  header,
  nav,
  page,
  viewKey,
}: {
  children: ReactNode
  className?: string
  header?: ReactNode
  nav?: ReactNode
  page: PageView
  viewKey?: string
}) => (
  <EntityVisibilityProvider visibleEntities={page.visibleEntities as any}>
    <CommandPalette />
    <BulkUploadProvider modalSlugPrefix={page.collectionSlug}>
      <ActionsProvider Actions={Object.fromEntries(page.viewActions.entries())} viewKey={viewKey}>
        {header}
        <div style={{ position: 'relative' }}>
          <DefaultTemplateWrapper baseClass={baseClass} className={className}>
            {nav}
            <div className={`${baseClass}__wrap`}>
              <AppHeader />
              <span className="sr-only" id="payload-main-content" tabIndex={-1} />
              {children}
            </div>
          </DefaultTemplateWrapper>
        </div>
      </ActionsProvider>
    </BulkUploadProvider>
  </EntityVisibilityProvider>
)
