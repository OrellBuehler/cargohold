use cargohold::{Select, SelectArgs};

pub fn force_select_global_select(args: SelectArgs) -> Option<Select> {
    let select = args.select?;
    if select.0.get("field1") == Some(&true.into()) {
        return Some(Select::include(["field1", "field2"]));
    }
    Some(select)
}
