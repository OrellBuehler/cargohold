import type { CollectionBeforeChangeHook } from 'payload'

const textOf = (node) => {
  if (node.text) return node.text
  return (node.children ?? []).map(textOf).join('')
}

export const outline: CollectionBeforeChangeHook = ({ data }) => {
  const headings = []
  const visit = (nodes, level = 0) => {
    for (const node of nodes ?? []) {
      if (node.type === 'heading') {
        headings.push({ level, text: textOf(node) })
        continue
      }
      visit(node.children, level + 1)
    }
  }
  visit(data.content?.root?.children)
  data.headings = headings
  return data
}
