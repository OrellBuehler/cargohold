use cargohold::{Select, SelectArgs};

// Not ported yet: select/getConfig.ts:149
//
// ({ select }) => {
//   if (!select) {
//     return undefined
//   }
//
//   if (select?.field1) {
//     return { field1: true, field2: true }
//   }
//
//   return select
// }
pub fn force_select_global_select(args: SelectArgs) -> Option<Select> {
    args.select
}
