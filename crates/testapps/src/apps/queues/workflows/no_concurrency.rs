use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/noConcurrency.ts:23
//
// async ({ inlineTask, job }) => {
//   const delayMs = job.input.delayMs ?? 100
//
//   await inlineTask('step1', {
//     task: async ({ req }) => {
//       // Create a simple doc to track execution order
//       await req.payload.create({
//         collection: 'simple',
//         data: {
//           title: `started:${job.input.resourceId}:${job.id}`,
//         },
//         overrideAccess: true,
//       })
//
//       // Simulate some work
//       await wait(delayMs)
//
//       return { output: {} }
//     },
//   })
//
//   await inlineTask('step2', {
//     task: async ({ req }) => {
//       // Create another doc to mark completion
//       await req.payload.create({
//         collection: 'simple',
//         data: {
//           title: `completed:${job.input.resourceId}:${job.id}`,
//         },
//         overrideAccess: true,
//       })
//
//       return { output: {} }
//     },
//   })
// }
pub fn no_concurrency_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/noConcurrency.ts:23",
    ))
}
