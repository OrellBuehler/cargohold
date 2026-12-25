use cargohold::{Collection, Error, FieldHookArgs, FieldHookOutput, Result, json, select, text};

pub fn before_validate_collection() -> Collection {
    Collection::new("before-validate")
        .field(text("title").before_validate(|_| json!("reset in beforeValidate")))
        .field(
            select("selection", [("a", "A"), ("b", "B")])
                .before_validate(selection_before_validate),
        )
        .versions(false)
}

// Not ported yet: hooks/collections/BeforeValidate/index.ts:34
//
// ({ value, previousValue, context }) => {
//   if (context.beforeValidateTest) {
//     if (value !== 'a') {
//       return 'beforeValidate value is incorrect'
//     }
//
//     if (previousValue !== 'b') {
//       return 'beforeValidate previousValue is incorrect'
//     }
//
//     return value
//   }
// }
fn selection_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/BeforeValidate/index.ts:34",
    ))
}
