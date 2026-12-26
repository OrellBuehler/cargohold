export const replaced: { contents: string; file: RegExp }[] = [
  {
    contents: `
import { TenantSelectionProviderClient } from './index.client.js'

export const TenantSelectionProvider = (props) => (
  <TenantSelectionProviderClient
    initialHasAccessToAllTenants={props.initialHasAccessToAllTenants}
    initialTenantOptions={props.initialTenantOptions}
    initialValue={props.initialValue}
    tenantsCollectionSlug={props.tenantsCollectionSlug}
  >
    {props.children}
  </TenantSelectionProviderClient>
)
`,
    file: /\/plugin-multi-tenant\/(dist|src)\/providers\/TenantSelectionProvider\/index\.(js|tsx)$/,
  },
  {
    contents: 'export const GlobalViewRedirect = () => null',
    file: /\/plugin-multi-tenant\/(dist|src)\/components\/GlobalViewRedirect\/index\.(js|ts)$/,
  },
  {
    contents: `
import { FormHeader, Logo, MinimalTemplate } from '@payloadcms/ui/rsc'

import { AllowButtons } from './AllowButtons/index.js'
import './index.css'

const restartSignIn = 'Start the sign-in again from your MCP client.'

const errors = {
  expired: { description: restartSignIn, heading: 'This sign-in request expired' },
  forbidden: {
    description: 'Ask an admin of this app if you need access.',
    heading: "Your account can't use MCP clients",
  },
  'invalid-link': { description: restartSignIn, heading: 'This sign-in link is invalid' },
}

export const MCPAuthorizeView = ({ consent, error }) => (
  <MinimalTemplate className="mcp-authorize">
    <div className="mcp-authorize__brand">
      <Logo />
    </div>
    <div lang="en">
      {consent ? (
        <>
          <FormHeader
            description={\`It will be able to use this app's MCP tools as \${consent.account}, and you will return to \${consent.returnHost}.\`}
            heading={\`Allow \${consent.clientName} to use your account?\`}
          />
          <form action={consent.action} method="post">
            <input name="consent" type="hidden" value={consent.value} />
            <AllowButtons />
          </form>
        </>
      ) : (
        <FormHeader {...errors[error]} />
      )}
    </div>
  </MinimalTemplate>
)
`,
    file: /\/plugin-mcp\/(dist|src)\/views\/Authorize\/index\.(js|tsx)$/,
  },
]

export const isReplaced = (path: string) => replaced.some(({ file }) => file.test(path))
