import type { Access } from 'payload'

export const ownTenants: Access = ({ req }) => {
  const tenants = (req.user?.tenants || []).map((item) =>
    typeof item.tenant === 'object' ? item.tenant.id : item.tenant,
  )
  return { tenant: { in: tenants } }
}
