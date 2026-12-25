use cargohold::{
    AfterChangeArgs, BeforeChangeArgs, BeforeOperationArgs, Collection, Document, Error,
    OperationArgs, Result, text,
};

pub fn context_hooks() -> Collection {
    Collection::new("context-hooks")
        .read_access(|_| true)
        .create_access(|_| true)
        .delete_access(|_| true)
        .update_access(|_| true)
        .before_operation(context_hooks_before_operation)
        .before_change(context_hooks_before_change)
        .after_change(context_hooks_after_change)
        .field(text("value"))
        .versions(false)
}

// Not ported yet: hooks/collections/ContextHooks/index.ts:14
//
// ({ context, args }) => {
//   const req: PayloadRequest = args.req
//
//   if (req.searchParams.size === 0) {
//     return args
//   }
//
//   req.searchParams.forEach((value, key) => {
//     if (key.startsWith('context_')) {
//       // Strip 'context_' from key, add it to context object and remove it from query params
//       const newKey = key.substring('context_'.length)
//       context[newKey] = value
//       req.searchParams.delete(key)
//     }
//   })
//
//   return args
// }
fn context_hooks_before_operation(_: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented(
        "hooks/collections/ContextHooks/index.ts:14",
    ))
}

// Not ported yet: hooks/collections/ContextHooks/index.ts:34
//
// ({ context, data, req }) => {
//   if (!context.secretValue) {
//     context.secretValue = 'secret'
//   }
//   if (req.context !== context) {
//     throw new Error('req.context !== context')
//   }
//   return data
// }
fn context_hooks_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/ContextHooks/index.ts:34",
    ))
}

// Not ported yet: hooks/collections/ContextHooks/index.ts:45
//
// async ({ context, doc, req }) => {
//   if (context.triggerAfterChange === false) {
//     // Make sure we don't trigger afterChange again and again in an infinite loop
//     return
//   }
//   await req.payload.update({
//     collection: contextHooksSlug,
//     id: doc.id,
//     data: {
//       value: context.secretValue ?? '',
//     },
//     req,
//     context: {
//       triggerAfterChange: false, // Make sure we don't trigger afterChange again and again in an infinite loop. This should be done via context and not a potential disableHooks property, as we want to specifically test the context functionality here
//     },
//     overrideAccess: true,
//   })
// }
fn context_hooks_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/ContextHooks/index.ts:45",
    ))
}
