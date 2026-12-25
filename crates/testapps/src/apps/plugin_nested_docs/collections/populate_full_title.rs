use cargohold::{
    FieldHookArgs, Value,
    js::{Js, Prop},
};

pub fn populate_full_title(args: FieldHookArgs) -> Option<Value> {
    let breadcrumbs = args.data.prop("breadcrumbs");
    let breadcrumbs = breadcrumbs.truthy_or(args.original_doc.prop("breadcrumbs"));
    let labels = breadcrumbs.list()?.iter();
    let labels: Vec<String> = labels.map(|row| row.prop("label").to_text()).collect();
    Some(labels.join(" > ").into())
}
