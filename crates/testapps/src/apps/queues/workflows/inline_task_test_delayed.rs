use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/inlineTaskTestDelayed.ts:12
//
// async ({ job, inlineTask }) => {
//   await inlineTask('1', {
//     task: async ({ input, req }) => {
//       // Wait 100ms
//       await new Promise((resolve) => setTimeout(resolve, 100))
//
//       const newSimple = await req.payload.create({
//         collection: 'simple',
//         req,
//         data: {
//           title: input.message,
//         },
//         overrideAccess: true,
//       })
//       await new Promise((resolve) => setTimeout(resolve, 100))
//
//       return {
//         output: {
//           simpleID: newSimple.id,
//         },
//       }
//     },
//     input: {
//       message: job.input.message,
//     },
//   })
// }
pub fn inline_task_test_delayed_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/inlineTaskTestDelayed.ts:12",
    ))
}
