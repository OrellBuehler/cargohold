import type { Endpoint } from 'payload'

export const inviteMember: Endpoint = {
  handler: async (req) => {
    try {
      const { email } = await req.json()
      const token = await req.payload.forgotPassword({
        collection: 'users',
        data: { email },
        disableEmail: true,
        req,
      })
      return Response.json({ token })
    } catch (error) {
      return Response.json(
        { error: error instanceof Error ? error.message : 'Unknown error' },
        { status: 500 },
      )
    }
  },
  method: 'post',
  path: '/invite',
}

export const showMember: Endpoint = {
  handler: async (req) => {
    const user = await req.payload
      .findByID({ id: req.routeParams.id, collection: 'users' })
      .catch(() => null)
    if (!user) {
      return Response.json({ error: 'No such member' }, { status: 404 })
    }
    const { email, ...member } = user
    const projects = Object.fromEntries(user.projects.map((project) => [project.id, project.title]))
    Object.assign(member, { knownAs: email.split('@')[0], projects })
    return Response.json(member)
  },
  method: 'get',
  path: '/members/:id',
}
