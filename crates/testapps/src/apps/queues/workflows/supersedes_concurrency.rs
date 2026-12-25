use cargohold::{ConcurrencyArgs, Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/supersedesConcurrency.ts:24
//
// ({ input, queue }) => `supersedes:${input.resourceId}`
pub fn supersedes_concurrency_concurrency(args: ConcurrencyArgs) -> String {
    args.queue
}

// Not ported yet: queues/workflows/supersedesConcurrency.ts:28
//
// async ({ inlineTask, job }) => {
//   const delayMs = job.input.delayMs ?? 100
//
//   await inlineTask('step1', {
//     task: async ({ req }) => {
//       await req.payload.create({
//         collection: 'simple',
//         data: {
//           title: `started:${job.input.resourceId}:${job.id}`,
//         },
//         overrideAccess: true,
//       })
//
//       await wait(delayMs)
//
//       return { output: {} }
//     },
//   })
//
//   await inlineTask('step2', {
//     task: async ({ req }) => {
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
pub fn supersedes_concurrency_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/supersedesConcurrency.ts:28",
    ))
}
