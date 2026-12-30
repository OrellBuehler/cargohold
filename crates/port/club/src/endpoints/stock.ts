import { APIError } from 'payload'
import type { Endpoint, PayloadRequest } from 'payload'
import { claiming, keyOf, together } from '../lib/claims'

type Move = { count: number; from: number; to: number }

const change = async (req: PayloadRequest, id: number, by: number) => {
  const good = await req.payload.findByID({ collection: 'goods', id, req })
  const stock = (good.stock ?? 0) + by
  const { name } = await req.payload.update({ collection: 'goods', data: { stock }, id, req })
  return { name, stock }
}

const moveOne = async (req: PayloadRequest, { count, from, to }: Move) =>
  claiming(req, [`good:${from}`, `good:${to}`], async () => {
    const target = await change(req, to, count)
    if (count > 50) throw new APIError(`Too many of ${target.name}`, 409)
    return { source: await change(req, from, -count), target }
  })

export const move: Endpoint = {
  handler: async (req) => {
    const body = (await req.json?.()) as Move
    const { source, target } = await moveOne(req, body)
    const isOpen = Boolean(req.transactionID)
    return Response.json({ isOpen, source, target })
  },
  method: 'post',
  path: '/move',
}

export const moveAll: Endpoint = {
  handler: async (req) => {
    const moves = (await req.json?.()) as Move[]
    const { isOwn, result } = await together(req, async () => {
      const done: string[] = []
      for (const one of moves) {
        const { source, target } = await moveOne(req, one)
        done.push(`${source.name} ${source.stock}, ${target.name} ${target.stock}`)
      }
      return done
    })
    return Response.json({ done: result, isOwn })
  },
  method: 'post',
  path: '/move-all',
}

export const tryMove: Endpoint = {
  handler: async (request) => {
    const { from, to } = request.query
    const before = request.transactionID
    const id = await request.payload.db.beginTransaction()
    request.transactionID = id ?? undefined
    try {
      const target = await change(request, Number(to), 1)
      const source = await change(request, Number(from), -1)
      return Response.json({ source, target })
    } catch (error) {
      return Response.json({ message: (error as Error).message }, { status: 400 })
    } finally {
      if (id) await request.payload.db.rollbackTransaction(id)
      request.transactionID = before
    }
  },
  method: 'get',
  path: '/try-move',
}

const PER_PAGE = BigInt(1_000)
const NEWEST = 5n * PER_PAGE

export const keys: Endpoint = {
  handler: async (req) => {
    const names = String(req.query.names ?? '').split(',')
    const first = keyOf(names[0])
    const number = BigInt(String(req.query.number ?? '7'))
    const page = number / PER_PAGE
    return Response.json({
      isNegative: first < 0n,
      isNewest: number + 1n >= NEWEST,
      keys: names.map((name) => keyOf(name).toString()),
      kind: typeof number,
      page: Number(page),
      rest: `${number % PER_PAGE} of ${NEWEST}`,
      short: first.toString(36),
      square: String(number ** 2n),
      text: page ? 'later' : 'first page',
    })
  },
  method: 'get',
  path: '/keys',
}
