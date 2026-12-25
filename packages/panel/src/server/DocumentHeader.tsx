import type { ReactNode } from 'react'

import {
  DocumentHeaderRoot,
  DocumentTabLink,
  RenderTitle,
  ShouldRenderTabs,
  useConfig,
} from '@payloadcms/ui'
import { Fragment, isValidElement } from 'react'

type Tab = {
  ariaLabel?: string
  href: string
  isActive?: boolean
  label: ReactNode
  newTab?: boolean
  Pill?: ReactNode
}

const DocumentTab = ({ label, Pill, ...tab }: Tab) => {
  const { config } = useConfig()
  return (
    <li>
      <DocumentTabLink {...tab} adminRoute={config.routes.admin} baseClass="doc-tab">
        <span className="doc-tab__label">
          {label}
          {Pill ? (
            <>
              &nbsp;
              {Pill}
            </>
          ) : null}
        </span>
      </DocumentTabLink>
    </li>
  )
}

export const DocumentHeader = ({
  AfterHeader,
  tabs,
}: {
  AfterHeader?: ReactNode
  tabs?: (ReactNode | Tab)[]
}) => (
  <DocumentHeaderRoot>
    <RenderTitle className="doc-header__title" />
    {tabs && (
      <ShouldRenderTabs>
        <div className="doc-tabs">
          <div className="doc-tabs__tabs-container">
            <ul className="doc-tabs__tabs">
              {tabs.map((tab, index) =>
                isValidElement(tab) ? (
                  <Fragment key={index}>{tab}</Fragment>
                ) : (
                  <DocumentTab key={index} {...(tab as Tab)} />
                ),
              )}
            </ul>
          </div>
        </div>
      </ShouldRenderTabs>
    )}
    {AfterHeader ? <div className="doc-header__after-header">{AfterHeader}</div> : null}
  </DocumentHeaderRoot>
)
