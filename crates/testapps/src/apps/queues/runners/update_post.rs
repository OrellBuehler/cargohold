use cargohold::{Error, Result, TaskArgs, TaskOutput};

// Not ported yet: queues/runners/updatePost.ts:3
//
// async ({ req, input }) => {
//   const postID =
//     typeof input.post === 'string' || typeof input.post === 'number' ? input.post : input.post.id
//
//   if (!postID) {
//     throw new Error('No post ID provided')
//   }
//
//   await req.payload.update({
//     collection: 'posts',
//     id: postID,
//     req,
//     data: {
//       jobStep1Ran: input.message,
//     },
//     overrideAccess: true,
//   })
//
//   return {
//     output: {
//       messageTwice: input.message + input.message,
//     },
//   }
// }
pub fn update_post_step1(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("queues/runners/updatePost.ts:3"))
}

// Not ported yet: queues/runners/updatePost.ts:28
//
// async ({ req, input, job }) => {
//   const postID =
//     typeof input.post === 'string' || typeof input.post === 'number' ? input.post : input.post.id
//
//   if (!postID) {
//     throw new Error('No post ID provided')
//   }
//
//   await req.payload.update({
//     collection: 'posts',
//     id: postID,
//     req,
//     data: {
//       jobStep2Ran: input.messageTwice + job.taskStatus.UpdatePost?.['1']?.output?.messageTwice,
//     },
//     overrideAccess: true,
//   })
//
//   return {
//     output: null,
//   }
// }
pub fn update_post_step2(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("queues/runners/updatePost.ts:28"))
}
