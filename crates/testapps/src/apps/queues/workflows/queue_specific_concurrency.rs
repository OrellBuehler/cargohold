use cargohold::{ConcurrencyArgs, Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/queueSpecificConcurrency.ts:24
//
// ({ input, queue }) => `${queue}:exclusive:${input.resourceId}`
pub fn queue_specific_concurrency_concurrency(args: ConcurrencyArgs) -> String {
    args.queue
}

// Not ported yet: queues/workflows/queueSpecificConcurrency.ts:25
//
// async ({ inlineTask, job }) => {
//   const delayMs = job.input.delayMs ?? 100
//
//   await inlineTask('step1', {
//     task: async ({ req }) => {
//       await req.payload.create({
//         collection: 'simple',
//         data: {
//           title: `started:${job.queue}:${job.input.resourceId}:${job.id}`,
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
//           title: `completed:${job.queue}:${job.input.resourceId}:${job.id}`,
//         },
//         overrideAccess: true,
//       })
//
//       return { output: {} }
//     },
//   })
// }
pub fn queue_specific_concurrency_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/queueSpecificConcurrency.ts:25",
    ))
}
