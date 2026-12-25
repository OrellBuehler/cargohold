export class Redirect extends Error {
  constructor(readonly url: string) {
    super(`Redirect to ${url}`)
  }
}

export class NotFound extends Error {}

export const redirect = (url: string): never => {
  throw new Redirect(url)
}

export const notFound = (): never => {
  throw new NotFound('Not found')
}
