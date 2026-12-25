use cargohold::{AfterOperationArgs, Collection, Error, OperationResult, Result, text};

pub fn after_operation_collection() -> Collection {
    Collection::new("afterOperation")
        .after_operation(after_operation_after_operation)
        .field(text("title").required())
        .versions(false)
}

// Not ported yet: hooks/collections/AfterOperation/index.ts:10
//
// ({ result, operation }) => {
//   if (operation === 'create') {
//     if ('docs' in result) {
//       return {
//         ...result,
//         docs: result.docs?.map((doc) => ({
//           ...doc,
//           title: 'Title created',
//         })),
//       }
//     }
//
//     return { ...result, title: 'Title created' }
//   }
//
//   if (operation === 'find') {
//     // Only modify the first doc for `find` operations.
//     // This is so that we can test against the other operations
//     return {
//       ...result,
//       docs: result.docs?.map((doc, index) =>
//         index === 0
//           ? {
//               ...doc,
//               title: 'Title read',
//             }
//           : doc,
//       ),
//     }
//   }
//
//   if (operation === 'findByID') {
//     return { ...result, title: 'Title read' }
//   }
//
//   if (operation === 'update') {
//     if ('docs' in result) {
//       return {
//         ...result,
//         docs: result.docs?.map((doc) => ({
//           ...doc,
//           title: 'Title updated',
//         })),
//       }
//     }
//   }
//
//   if (operation === 'updateByID') {
//     return { ...result, title: 'Title updated' }
//   }
//
//   return result
// }
fn after_operation_after_operation(_: AfterOperationArgs) -> Result<Option<OperationResult>> {
    Err(Error::not_implemented(
        "hooks/collections/AfterOperation/index.ts:10",
    ))
}
