use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, Js, Prop, add, run},
    json,
};

pub fn add_total(args: BeforeChangeArgs) -> Option<Document> {
    let items = args
        .data
        .prop("items")
        .defined_or(args.original_doc.prop("items"))
        .defined_or(json!([]));
    let total = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in items.list().into_iter().flatten() {
            sum = run(|| {
                Some(add(
                    sum.kept_number(),
                    item.prop("price").truthy_or(0).to_number()
                        * item.prop("quantity").truthy_or(1).to_number(),
                ))
            });
        }
        sum
    });
    Some(args.data.with(
        "total",
        ((total.kept_number().to_number() * 100.0) + 0.5).floor() / 100.0,
    ))
}
