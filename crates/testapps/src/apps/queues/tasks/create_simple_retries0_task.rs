use cargohold::{Error, Result, TaskArgs, TaskOutput};

// Not ported yet: queues/tasks/CreateSimpleRetries0Task.ts:24
//
// async ({ input, req }) => {
//   if (input.shouldFail) {
//     throw new Error('Failed on purpose')
//   }
//   const newSimple = await req.payload.create({
//     collection: 'simple',
//     req,
//     data: {
//       title: input.message,
//     },
//     overrideAccess: true,
//   })
//   return {
//     output: {
//       simpleID: newSimple.id,
//     },
//   }
// }
pub fn create_simple_retries0_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented(
        "queues/tasks/CreateSimpleRetries0Task.ts:24",
    ))
}
