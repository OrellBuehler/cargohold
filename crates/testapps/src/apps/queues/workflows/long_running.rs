use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/longRunning.ts:16
//
// async ({ inlineTask, job, req }) => {
//   for (let i = 0; i < 4; i += 1) {
//     await inlineTask(String(i), {
//       task: async () => {
//         // Wait 500ms
//         await new Promise((resolve) => setTimeout(resolve, 500))
//         return {
//           output: {},
//         }
//       },
//     })
//   }
//
//   if (job.input.postTitle) {
//     await req.payload.create({
//       collection: 'posts',
//       data: {
//         title: job.input.postTitle,
//       },
//       req,
//       overrideAccess: true,
//     })
//   }
// }
pub fn long_running_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented("queues/workflows/longRunning.ts:16"))
}
