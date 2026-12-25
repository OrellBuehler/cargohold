use cargohold::{Collection, Error, FieldHookArgs, FieldHookOutput, Result, text};

pub fn hooks() -> Collection {
    Collection::new("hooks")
        .update_access(|_| true)
        .field(
            text("cannotMutateRequired")
                .update_access(|_| false)
                .required(),
        )
        .field(
            text("cannotMutateNotRequired")
                .update_access(|_| false)
                .before_change(cannot_mutate_not_required_before_change),
        )
        .field(text("canMutate").update_access(|_| true))
        .versions(false)
}

// Not ported yet: access-control/collections/hooks/index.ts:27
//
// ({ value }) => {
//   if (!value) {
//     return 'no value found'
//   }
//   return value
// }
fn cannot_mutate_not_required_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "access-control/collections/hooks/index.ts:27",
    ))
}
