use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/parallelTaskWorkflow.ts:12
//
// async ({ job, inlineTask }) => {
//   const taskIDs = Array.from({ length: job.input.amount }, (_, i) => i + 1).map((i) =>
//     i.toString(),
//   )
//
//   await Promise.all(
//     taskIDs.map(async (taskID) => {
//       return await inlineTask(`parallel task ${taskID}`, {
//         task: async ({ req }) => {
//           const newSimple = await req.payload.db.create({
//             collection: 'simple',
//             data: {
//               title: 'parallel task ' + taskID,
//             },
//           })
//           return {
//             output: {
//               simpleID: newSimple.id,
//             },
//           }
//         },
//       })
//     }),
//   )
// }
pub fn parallel_task_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/parallelTaskWorkflow.ts:12",
    ))
}
