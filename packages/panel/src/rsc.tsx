import type { ComponentType, ReactElement, ReactNode } from 'react'

import { useNavigation } from './router.tsx'
import * as panel from './server/index.ts'

export * from '@payloadcms/ui'
export {
  ActivityWidget,
  CollectionCards,
  CollectionQueryWidget,
  DefaultNav,
  DocumentHeader,
  LLMInstructionsCell,
  UploadDropzoneWidget,
  WelcomeWidget,
} from './server/index.ts'

const view = (View: ComponentType<any>) => (props: Record<string, unknown>) => <View {...props} />

export const CreateFirstUserView = view(panel.CreateFirstUserView)
export const DefaultDashboard = view(panel.DefaultDashboard)
export const ForgotPasswordView = view(panel.ForgotPasswordView)
export const LoginView = view(panel.LoginView)
export const LogoutView = view(panel.LogoutView)
export const ResetPassword = view(panel.ResetPassword)
export const UnauthorizedView = view(panel.UnauthorizedView)
export const Verify = view(panel.Verify)

export const DefaultTemplate = ({
  children,
  className,
}: {
  children?: ReactNode
  className?: string
}) => {
  const { page, pathname } = useNavigation().state
  return (
    <panel.DefaultTemplate {...page.templateProps} className={className} page={page} viewKey={pathname}>
      {children}
    </panel.DefaultTemplate>
  )
}

export const MinimalTemplate = ({
  children,
  className,
}: {
  children?: ReactNode
  className?: string
}) => <panel.MinimalTemplate className={className}>{children}</panel.MinimalTemplate>

export const Logo = () => {
  const { props } = (useNavigation().state.page.view ?? {}) as ReactElement<{ CustomLogo?: ReactNode }>
  return props?.CustomLogo ?? <panel.Logo />
}
