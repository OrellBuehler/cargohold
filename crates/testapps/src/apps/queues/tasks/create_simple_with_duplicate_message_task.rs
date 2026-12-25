use cargohold::{Error, Result, TaskArgs, TaskOutput};

// Not ported yet: queues/tasks/CreateSimpleWithDuplicateMessageTask.ts:25
//
// async ({ input, req }) => {
//   if (input.shouldFail) {
//     throw new Error('Failed on purpose')
//   }
//   const newSimple = await req.payload.create({
//     collection: 'simple',
//     req,
//     data: {
//       title: input.message + input.message,
//     },
//     overrideAccess: true,
//   })
//   return {
//     output: {
//       simpleID: newSimple.id,
//     },
//   }
// }
pub fn create_simple_with_duplicate_message_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented(
        "queues/tasks/CreateSimpleWithDuplicateMessageTask.ts:25",
    ))
}
