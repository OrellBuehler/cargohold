export const createHash = () => {
  let text = ''
  const hash = {
    digest: () => encodeURIComponent(text),
    update: (value: string) => {
      text += value
      return hash
    },
  }
  return hash
}

export const getPayloadPopulateFn = async ({ req }: { req: any }) => req.populate

export const randomUUID = () => crypto.randomUUID()
