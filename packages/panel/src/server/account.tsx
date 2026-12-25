import type {
  DocumentPreferences,
  FormState,
  LanguageOptions,
  LoginWithUsernameOptions,
  SanitizedDocumentPermissions,
} from 'payload'
import type { ReactNode } from 'react'

import {
  CreateFirstUserClient,
  LoginForm,
  useAuth,
  useConfig,
  useSearchParams,
  useTranslation,
  VerifyClient,
} from '@payloadcms/ui'
import { ForgotPasswordView as ForgotPassword } from '@payloadcms/ui/views/ForgotPassword'
import { LogoutView as Logout } from '@payloadcms/ui/views/Logout'
import { ResetPassword as Reset } from '@payloadcms/ui/views/ResetPassword'
import {
  UnauthorizedView as Unauthorized,
  UnauthorizedViewWithGutter,
} from '@payloadcms/ui/views/Unauthorized'
import { formatAdminURL } from 'payload/shared'

import { Settings } from '../../node_modules/@payloadcms/ui/dist/views/Account/Settings/index.js'
import { Logo } from './Logo.tsx'

const useViewProps = (): any => {
  const { config } = useConfig()
  const { user } = useAuth()
  const { i18n } = useTranslation()
  return { initPageResult: { req: { i18n, payload: { config }, user } } }
}

export const AccountSettings = ({ languageOptions }: { languageOptions: LanguageOptions }) => {
  const { config } = useConfig()
  const { user } = useAuth()
  const { i18n } = useTranslation()
  return (
    <Settings
      i18n={i18n as any}
      languageOptions={languageOptions}
      payload={undefined as any}
      theme={config.admin.theme}
      user={user!}
    />
  )
}

export const CreateFirstUserView = (props: {
  docPermissions: SanitizedDocumentPermissions
  docPreferences: DocumentPreferences
  initialState: FormState
  loginWithUsername?: false | LoginWithUsernameOptions
  userSlug: string
}) => {
  const { t } = useTranslation()
  return (
    <div className="create-first-user">
      <div className="create-first-user__header">
        <h1>{t('general:welcome')}</h1>
        <p>{t('authentication:beginCreateFirstUser')}</p>
      </div>
      <CreateFirstUserClient {...props} />
    </div>
  )
}

export const ForgotPasswordView = () => <ForgotPassword {...useViewProps()} />

export const LoginView = ({
  afterLogin,
  beforeLogin,
  Logo: CustomLogo,
  ...prefill
}: {
  afterLogin?: ReactNode
  beforeLogin?: ReactNode
  Logo?: ReactNode
  prefillEmail?: string
  prefillPassword?: string
  prefillUsername?: string
}) => {
  const { config, getEntityConfig } = useConfig()
  const redirect = useSearchParams().getAll('redirect')
  const { auth } = getEntityConfig({ collectionSlug: config.admin.user }) ?? {}
  return (
    <>
      <div className="login__brand">{CustomLogo ?? <Logo />}</div>
      {beforeLogin}
      {!auth?.disableLocalStrategy && (
        <LoginForm
          {...prefill}
          searchParams={{ redirect: redirect.length > 1 ? redirect : redirect[0]! }}
        />
      )}
      {afterLogin}
    </>
  )
}

export const LogoutView = ({
  inactivity,
  user,
}: {
  inactivity?: boolean
  user?: { collection: string; id: number | string }
}) => {
  const { config } = useConfig()
  const redirect = useSearchParams().get('redirect')
  return (
    <Logout
      {...({
        inactivity,
        initPageResult: { req: { payload: { config }, user: inactivity ? undefined : user } },
        searchParams: { redirect },
      } as any)}
    />
  )
}

export const ResetPassword = ({ token }: { token: string }) => (
  <Reset {...useViewProps()} params={{ segments: ['reset', token] }} />
)

export const UnauthorizedView = ({ withGutter }: { withGutter?: boolean }) => {
  const props = useViewProps()
  return withGutter ? <UnauthorizedViewWithGutter {...props} /> : <Unauthorized {...props} />
}

export const Verify = ({ error, Logo: CustomLogo }: { error?: string; Logo?: ReactNode }) => {
  const { config } = useConfig()
  return (
    <>
      <div className="verify__brand">{CustomLogo ?? <Logo />}</div>
      {error ? (
        <h2>{error}</h2>
      ) : (
        <VerifyClient
          loginRoute={formatAdminURL({ adminRoute: config.routes.admin, path: '/login' })}
        />
      )}
    </>
  )
}
