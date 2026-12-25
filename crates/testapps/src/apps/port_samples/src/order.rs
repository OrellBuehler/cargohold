use cargohold::{
    BeforeChangeArgs, Document, Error, Result,
    js::{Assign, Collator, Js, Prop, Take, join_lists},
};

pub fn order_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data
        .rearrange_at(&["tags"], |list| list.sorted(|a, b| a.locale_compare(b)));
    args.data.rearrange_at(&["items"], |list| {
        list.sorted(|a, b| {
            a.prop("name")
                .locale_compare(b.prop("name"))
                .truthy_or(b.prop("price").to_number() - a.prop("price").to_number())
                .to_number()
        })
    });
    Some(args.data)
}

pub fn order_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = join_lists([args.data.prop("tags").cloned()]).sorted(|one, two| {
        Collator::new("de")
            .numeric()
            .sensitivity("base")
            .compare(one, two)
    });
    args.data.assign("tags", value);
    let value = Collator::new("de")
        .numeric()
        .sensitivity("base")
        .compare(args.data.prop("name"), "O 2");
    args.data.assign("order", value);
    Some(args.data)
}

pub fn order_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("tags").sorted(|a, b| {
        Collator::new(&args.data.prop("locale").defined_or("de").to_text())
            .numeric()
            .compare(b, a)
    });
    args.data.assign("tags", value);
    let value = Collator::default()
        .sensitivity("accent")
        .compare(args.data.prop("name"), "m")
        > 0.0;
    args.data.assign("isLast", value);
    Some(args.data)
}

// Not ported yet: src/order.ts:27
//
// () => {
//   const all = [...names, ...words, ...signs]
//   return {
//     cases: [...all].sort(new Intl.Collator('fr', { sensitivity: 'case' }).compare),
//     danish: [...all].sort(new Intl.Collator('da').compare),
//     plain: [...all].sort((a, b) => a.localeCompare(b)),
//     swedish: [...all].sort(new Intl.Collator('sv').compare),
//   }
// }
pub fn order_before_change_4(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("src/order.ts:27"))
}
