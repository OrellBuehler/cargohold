export let count = 10

export const seen = new Set<string>()

seen.add('b')

export const nextNumber = () => {
  count++
  return count
}
