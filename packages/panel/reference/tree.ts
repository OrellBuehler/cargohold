import { isValidElement } from 'react'

const childrenOf = (node: any): any[] =>
  Array.isArray(node) ? node : isValidElement<any>(node) ? [node.props.children].flat() : []

const is = (node: any, type: any) =>
  isValidElement(node) &&
  (node.type === type || (typeof type !== 'string' && type.$$id && (node.type as any).$$id === type.$$id))

export const search = (node: any, type: any): any => {
  if (is(node, type)) {
    return node
  }
  for (const child of childrenOf(node)) {
    const found = search(child, type)
    if (found) {
      return found
    }
  }
}

export const find = (node: any, type: any): any => {
  const found = search(node, type)
  if (!found) {
    throw new Error(`Payload no longer renders ${type.$$id ?? type.name ?? type} here`)
  }
  return found
}

export const children = childrenOf
