use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/subTask.ts:12
//
// async ({ job, inlineTask }) => {
//   await inlineTask('create two docs', {
//     task: async ({ input, inlineTask }) => {
//       const { newSimple } = await inlineTask('create doc 1', {
//         task: async ({ req }) => {
//           const newSimple = await req.payload.create({
//             collection: 'simple',
//             req,
//             data: {
//               title: input.message,
//             },
//             overrideAccess: true,
//           })
//           return {
//             output: {
//               newSimple,
//             },
//           }
//         },
//       })
//
//       const { newSimple2 } = await inlineTask('create doc 2', {
//         task: async ({ req }) => {
//           const newSimple2 = await req.payload.create({
//             collection: 'simple',
//             req,
//             data: {
//               title: input.message,
//             },
//             overrideAccess: true,
//           })
//           return {
//             output: {
//               newSimple2,
//             },
//           }
//         },
//       })
//       return {
//         output: {
//           simpleID1: newSimple.id,
//           simpleID2: newSimple2.id,
//         },
//       }
//     },
//     input: {
//       message: job.input.message,
//     },
//   })
// }
pub fn sub_task_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented("queues/workflows/subTask.ts:12"))
}
