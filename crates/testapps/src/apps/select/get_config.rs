use cargohold::{Select, SelectArgs, js::Js};

pub fn force_select_global_select(args: SelectArgs) -> Option<Select> {
    let select = args.select?;
    if select.0.get("field1").is_truthy() {
        return Some(Select::include(["field1", "field2"]));
    }
    Some(select)
}
