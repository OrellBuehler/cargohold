use cargohold::{
    BeforeOperationArgs, Error, Global, OperationArgs, Result, number, relationship, text,
};

use crate::apps::field_access_context::shared;

pub fn access_context_global() -> Global {
    Global::new("field-access-context-global")
        .before_operation(field_access_context_global_before_operation)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(number("count"))
        .field(text("globalReadProbe").read_access(shared::access_create_probe_create_access))
        .field(relationship("globalChild", "field-access-context-children"))
}

// Not ported yet: field-access-context/globals/AccessContextGlobal.ts:9
//
// ({ args, operation }) => {
//   if (operation === 'update') {
//     recordUpdateOperation({ slug: globalSlug })
//   }
//   return args
// }
fn field_access_context_global_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented(
        "field-access-context/globals/AccessContextGlobal.ts:9",
    ))
}
