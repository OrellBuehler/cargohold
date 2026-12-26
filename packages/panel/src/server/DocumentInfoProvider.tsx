import { DocumentInfoProvider as Provider } from '@payloadcms/ui'
import { type ComponentProps, createContext, use } from 'react'

export const ReturningContext = createContext(false)

export const DocumentInfoProvider = (props: ComponentProps<typeof Provider>) => {
  const isReturning = use(ReturningContext)
  return <Provider {...props} initialState={isReturning ? undefined : props.initialState} />
}
