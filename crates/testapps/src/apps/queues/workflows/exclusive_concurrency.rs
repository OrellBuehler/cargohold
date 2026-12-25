use cargohold::{ConcurrencyArgs, Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/exclusiveConcurrency.ts:24
//
// ({ input }) => `exclusive:${input.resourceId}`
pub fn exclusive_concurrency_concurrency(args: ConcurrencyArgs) -> String {
    args.queue
}

// Not ported yet: queues/workflows/exclusiveConcurrency.ts:25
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
pub fn exclusive_concurrency_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/exclusiveConcurrency.ts:25",
    ))
}
