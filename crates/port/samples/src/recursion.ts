import type { CollectionBeforeChangeHook } from 'payload'

const extractText = (node) => {
  if (!node) return ''
  if (node.text) return node.text
  if (Array.isArray(node.children)) return node.children.map(extractText).join(' ')
  return ''
}

function flatten(nodes, level = 0) {
  return nodes.flatMap((node) => [
    { type: node.type, level },
    ...flatten(node.children ?? [], level + 1),
  ])
}

const factorial = (n) => {
  if (n <= 1) return 1
  return n * factorial(n - 1)
}

const findBlock = (nodes, type) => {
  for (const node of nodes) {
    if (node.type === type) return node
    const found = findBlock(node.children || [], type)
    if (found) return found
  }
  return null
}

const outline = (node, level) => {
  if (!node.children) return { type: node.type }
  return { type: node.type, inside: outlineAll(node.children, level + 1) }
}

const outlineAll = (nodes, level) => {
  if (level > 3) return []
  const kept = nodes.filter((node) => node.type)
  return kept.map((node) => outline(node, level))
}

const isEven = (n) => {
  if (n === 0) return true
  return isOdd(n - 1)
}

const isOdd = (n) => {
  if (n === 0) return false
  return isEven(n - 1)
}

const checkNode = (node, depth) => {
  if (depth > 2) throw new Error(`too deep at ${node.type}`)
  return checkNodes(node.children ?? [], depth + 1)
}

const checkNodes = (nodes, depth) => {
  let checked = nodes.length
  for (const node of nodes) checked += checkNode(node, depth)
  return checked
}

const pause = (time = 1) => new Promise((resolve) => setTimeout(resolve, time))

const weigh = async (node, allowed) => {
  await pause()
  if (!allowed.includes(node.type)) throw new Error(`${node.type} is not allowed`)
  return 1 + (await weighAll(node.children, allowed))
}

const weighAll = async (nodes, allowed) => {
  let sum = 0
  for (const node of nodes || []) sum += await weigh(node, allowed)
  return sum
}

export const recursion: CollectionBeforeChangeHook[] = [
  ({ data }) => {
    const depth = (n) => (n <= 0 ? 0 : 1 + depth(n - 1))
    data.depth = depth(3)
    return data
  },
  ({ data }) => {
    data.excerpt = extractText(data.content.root).slice(0, 200)
    data.words = extractText(data.content.root).split(/\s+/).filter(Boolean).length
    return data
  },
  ({ data }) => {
    const ids = []
    const walk = (nodes) => {
      for (const node of nodes || []) {
        ids.push(node.type)
        if (node.children) walk(node.children)
      }
    }
    walk(data.content.root.children)
    data.types = ids
    return data
  },
  ({ data }) => {
    let count = 0
    function visit(node) {
      count += 1
      node.children?.forEach((child) => visit(child))
    }
    visit(data.content.root)
    data.count = count
    return data
  },
  ({ data }) => {
    data.flat = flatten(data.content.root.children)
    return data
  },
  ({ data }) => {
    const strip = (value) => {
      if (Array.isArray(value)) return value.map((item) => strip(item))
      if (value && typeof value === 'object') {
        const result = {}
        for (const [key, inner] of Object.entries(value)) {
          if (key === 'price') continue
          result[key] = strip(inner)
        }
        return result
      }
      return value
    }
    data.items = strip(data.items)
    return data
  },
  ({ data }) => {
    const seen = {}
    const count = ({ type, children }) => {
      seen[type] = (seen[type] || 0) + 1
      if (children) children.forEach(count)
    }
    count(data.content.root)
    data.seen = seen
    return data
  },
  ({ data }) => {
    data.items = data.items.map((item) => ({ ...item, value: factorial(item.quantity || 1) }))
    return data
  },
  ({ data }) => {
    data.block = findBlock(data.content.root.children, 'item')
    data.none = findBlock(data.content.root.children, 'zz')
    return data
  },
  ({ data }) => {
    data.outline = outline(data.content.root, 0)
    data.even = [isEven(4), isEven(7), isOdd(3)]
    return data
  },
  ({ data }) => {
    try {
      data.checked = checkNode(data.content.root, 0)
      data.unchecked = checkNodes([data.content.root], 1)
    } catch (error) {
      data.failed = error.message
    }
    return data
  },
  async ({ data }) => {
    const known = ['root', 'paragraph', 'list', 'item']
    data.weight = await weigh(data.content.root, [...known, 'text'])
    try {
      data.others = await weighAll(data.content.root.children, known)
    } catch (error) {
      data.others = error.message
    }
    return data
  },
]
