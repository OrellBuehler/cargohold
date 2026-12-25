import type { ReactNode } from 'react'

import { useNavigation } from './router.tsx'
import {
  DefaultTemplate as PanelTemplate,
  MinimalTemplate as PanelMinimalTemplate,
} from './server/index.ts'

export * from '@payloadcms/ui'
export {
  ActivityWidget,
  CollectionCards,
  CollectionQueryWidget,
  CreateFirstUserView,
  DefaultNav,
  DocumentHeader,
  ForgotPasswordView,
  LLMInstructionsCell,
  LoginView,
  LogoutView,
  ResetPassword,
  UnauthorizedView,
  UploadDropzoneWidget,
  Verify,
  WelcomeWidget,
} from './server/index.ts'

export const DefaultTemplate = ({
  children,
  className,
}: {
  children?: ReactNode
  className?: string
}) => {
  const { page, pathname } = useNavigation().state
  return (
    <PanelTemplate {...page.templateProps} className={className} page={page} viewKey={pathname}>
      {children}
    </PanelTemplate>
  )
}

export const MinimalTemplate = ({
  children,
  className,
}: {
  children?: ReactNode
  className?: string
}) => <PanelMinimalTemplate className={className}>{children}</PanelMinimalTemplate>
