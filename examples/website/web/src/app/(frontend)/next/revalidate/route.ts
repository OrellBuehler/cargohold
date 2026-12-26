import { revalidatePath, revalidateTag } from 'next/cache'
import { NextRequest } from 'next/server'

type Change = {
  path?: string
  profile?: string
  tag?: string
  type?: 'layout' | 'page'
}

export async function POST(req: NextRequest): Promise<Response> {
  const secret = process.env.REVALIDATE_SECRET

  if (!secret || req.headers.get('authorization') !== `Bearer ${secret}`) {
    return new Response('You are not allowed to revalidate this website', { status: 403 })
  }

  const { path, profile = 'max', tag, type }: Change = await req.json()

  if (path) revalidatePath(path, type)
  if (tag) revalidateTag(tag, profile)

  return Response.json({ revalidated: true })
}
