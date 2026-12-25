use cargohold::{Collection, Select, SelectArgs, text};

pub fn force_select() -> Collection {
    Collection::new("force-select")
        .field(text("text"))
        .field(text("field1"))
        .field(text("field2"))
        .select(force_select_select)
}

// Not ported yet: select/collections/ForceSelect/index.tsx:19
//
// ({ select }) => {
//   if (!select) {
//     return undefined
//   }
//
//   if (select.field1) {
//     return {
//       ...select,
//       field2: true,
//     }
//   }
//
//   return select
// }
fn force_select_select(args: SelectArgs) -> Option<Select> {
    args.select
}
