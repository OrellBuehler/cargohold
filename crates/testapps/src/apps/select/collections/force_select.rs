use cargohold::{Collection, Select, SelectArgs, text};

pub fn force_select() -> Collection {
    Collection::new("force-select")
        .field(text("text"))
        .field(text("field1"))
        .field(text("field2"))
        .select(force_select_select)
}

fn force_select_select(args: SelectArgs) -> Option<Select> {
    let mut select = args.select?;
    if select.0.get("field1") == Some(&true.into()) {
        select.0.insert("field2".into(), true.into());
    }
    Some(select)
}
