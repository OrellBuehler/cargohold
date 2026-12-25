import { createContext, type ReactNode, use } from 'react'

export const ChildrenContext = createContext<ReactNode>(null)

export const Children = () => use(ChildrenContext)
