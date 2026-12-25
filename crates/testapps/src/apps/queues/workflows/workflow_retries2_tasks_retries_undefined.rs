use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/workflowRetries2TasksRetriesUndefined.ts:14
//
// async ({ job, tasks, req }) => {
//   const updatedJob = await req.payload.update({
//     collection: 'payload-jobs',
//     data: {
//       input: {
//         ...job.input,
//         amountRetried:
//           // @ts-expect-error amountRetried is new arbitrary data and not in the type
//           job.input.amountRetried !== undefined ? job.input.amountRetried + 1 : 0,
//       },
//     },
//     id: job.id,
//     overrideAccess: true,
//   })
//   job.input = updatedJob.input as any
//
//   await tasks.CreateSimpleRetriesUndefined('1', {
//     input: {
//       message: job.input.message,
//     },
//   })
//
//   // At this point there should always be one post created.
//   // job.input.amountRetried will go up to 2 as CreatePost has 2 retries
//   await tasks.CreateSimpleRetriesUndefined('2', {
//     input: {
//       message: job.input.message,
//       shouldFail: true,
//     },
//   })
//   // This will never be reached
// }
pub fn workflow_retries2_tasks_retries_undefined_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/workflowRetries2TasksRetriesUndefined.ts:14",
    ))
}
