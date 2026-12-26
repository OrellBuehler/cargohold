use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, Js, Prop, Take, add, values},
};

pub fn merge_items(mut args: BeforeChangeArgs) -> Option<Document> {
    if !args.data.prop("items").length().is_truthy() {
        return Some(args.data);
    }
    for at in (0..=(args.data.prop("items").length().to_number() - 1.0).max(-1.0) as i64).rev() {
        if !args
            .data
            .prop("items")
            .prop(at)
            .prop("quantity")
            .is_truthy()
        {
            args.data.splice_at(&["items"], at, 1, Value::Null);
        }
    }
    let mut merged = Document::new();
    for item in args.data.prop("items").list().into_iter().flatten() {
        let value = merged.prop(&item.prop("title").to_text()).defined_or(
            Document::new()
                .with("title", item.prop("title"))
                .with("price", item.prop("price"))
                .with("quantity", 0),
        );
        merged.assign(&item.prop("title").to_text(), value);
        let value = add(
            merged.prop(&item.prop("title").to_text()).prop("quantity"),
            item.prop("quantity"),
        );
        merged.assign_at(&[&item.prop("title").to_text(), "quantity"], value);
    }
    args.data.assign("items", values(&merged));
    args.data.rearrange_at(&["items"], |list| {
        list.sorted(|a, b| b.prop("price").to_number() - a.prop("price").to_number())
    });
    Some(args.data)
}
