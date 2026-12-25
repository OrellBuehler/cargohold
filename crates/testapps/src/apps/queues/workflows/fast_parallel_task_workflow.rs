use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/fastParallelTaskWorkflow.ts:12
//
// async ({ job, inlineTask }) => {
//   const taskFunctions = []
//   for (let i = 0; i < job.input.amount; i++) {
//     const idx = i + 1
//     taskFunctions.push(async () => {
//       return await inlineTask(`fast parallel task ${idx}`, {
//         input: {
//           test: idx,
//         },
//         task: () => {
//           return {
//             output: {
//               taskID: idx.toString(),
//             },
//           }
//         },
//       })
//     })
//   }
//
//   await Promise.all(taskFunctions.map((f) => f()))
// }
pub fn fast_parallel_task_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/fastParallelTaskWorkflow.ts:12",
    ))
}
