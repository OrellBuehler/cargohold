use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/updatePost.ts:20
//
// async ({ job, tasks }) => {
//   await tasks.UpdatePost('1', {
//     input: {
//       post: job.input.post,
//       message: job.input.message,
//     },
//   })
//
//   await tasks.UpdatePostStep2('2', {
//     input: {
//       // @ts-expect-error
//       post: job.taskStatus.UpdatePost['1'].input.post,
//       // @ts-expect-error
//       messageTwice: job.taskStatus.UpdatePost['1'].output.messageTwice,
//     },
//   })
// }
pub fn update_post_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented("queues/workflows/updatePost.ts:20"))
}
