use cargohold::{
    Document, Error, FieldHookArgs, FieldHookOutput, Global, GlobalAfterChangeArgs,
    GlobalBeforeValidateArgs, GlobalReadHookArgs, Result, text,
};

pub fn data_hooks_global() -> Global {
    Global::new("data-hooks-global")
        .read_access(|_| true)
        .update_access(|_| true)
        .before_change(data_hooks_global_before_change)
        .before_read(data_hooks_global_before_read)
        .after_read(data_hooks_global_after_read)
        .after_change(data_hooks_global_after_change)
        .field(
            text("field_globalAndField")
                .before_change(field_global_and_field_before_change)
                .after_read(field_global_and_field_after_read),
        )
        .field(text("global_beforeChange_global"))
        .field(text("global_afterChange_global"))
        .field(text("global_beforeRead_global"))
        .field(text("global_afterRead_global"))
        .versions(false)
}

// Not ported yet: hooks/globals/Data/index.ts:13
//
// ({ data, global, context }) => {
//   context['global_beforeChange_global'] = JSON.stringify(global)
//
//   return data
// }
fn data_hooks_global_before_change(_: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/globals/Data/index.ts:13"))
}

// Not ported yet: hooks/globals/Data/index.ts:20
//
// ({ context, global }) => {
//   context['global_beforeRead_global'] = JSON.stringify(global)
// }
fn data_hooks_global_before_read(_: GlobalReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/globals/Data/index.ts:20"))
}

// Not ported yet: hooks/globals/Data/index.ts:25
//
// ({ context, global, doc }) => {
//   context['global_afterRead_global'] = JSON.stringify(global)
//
//   // Needs to be done for both afterRead (for findOne test) and afterChange (for update test)
//   for (const contextKey in context) {
//     if (contextKey.startsWith('global_')) {
//       doc[contextKey] = context[contextKey]
//     }
//   }
//   return doc
// }
fn data_hooks_global_after_read(_: GlobalReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/globals/Data/index.ts:25"))
}

// Not ported yet: hooks/globals/Data/index.ts:38
//
// ({ context, global, doc }) => {
//   context['global_afterChange_global'] = JSON.stringify(global)
//
//   // Needs to be done for both afterRead (for findOne test) and afterChange (for update test), as afterChange is called after afterRead
//   for (const contextKey in context) {
//     if (contextKey.startsWith('global_')) {
//       doc[contextKey] = context[contextKey]
//     }
//   }
//
//   return doc
// }
fn data_hooks_global_after_change(_: GlobalAfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/globals/Data/index.ts:38"))
}

// Not ported yet: hooks/globals/Data/index.ts:58
//
// ({ global, field, context, value }) => {
//   context['field_beforeChange_GlobalAndField'] =
//     JSON.stringify(global) + JSON.stringify(field)
//
//   return value
// }
fn field_global_and_field_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/globals/Data/index.ts:58"))
}

// Not ported yet: hooks/globals/Data/index.ts:67
//
// ({ global, field, context }) => {
//   if (context['field_beforeChange_GlobalAndField_override']) {
//     return context['field_beforeChange_GlobalAndField_override']
//   }
//
//   return (
//     (context['field_beforeChange_GlobalAndField'] as string) +
//     JSON.stringify(global) +
//     JSON.stringify(field)
//   )
// }
fn field_global_and_field_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/globals/Data/index.ts:67"))
}
