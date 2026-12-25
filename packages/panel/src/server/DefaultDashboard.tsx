import type { ReactNode } from 'react'

import { Gutter, ModularDashboardClient } from '@payloadcms/ui'

export const DefaultDashboard = ({
  afterDashboard,
  beforeDashboard,
  layout,
  widgets,
}: {
  afterDashboard?: ReactNode
  beforeDashboard?: ReactNode
  layout: any[]
  widgets: any[]
}) => (
  <Gutter className="dashboard">
    {beforeDashboard}
    <div>
      <ModularDashboardClient clientLayout={layout} widgets={widgets} />
    </div>
    {afterDashboard}
  </Gutter>
)
