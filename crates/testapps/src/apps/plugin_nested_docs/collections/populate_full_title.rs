use cargohold::{
    FieldHookArgs, Value,
    js::{Js, Prop, run},
};

fn generate_full_title(breadcrumbs: Option<&Value>) -> Option<Value> {
    if breadcrumbs.is_array() {
        return run(|| {
            let mut title: Option<Value> = Some(Value::from(""));
            for (breadcrumb, i) in breadcrumbs.list().into_iter().flatten().zip(0i64..) {
                title = run(|| {
                    if i == 0 {
                        return Some(Value::from(breadcrumb.prop("label").to_text()));
                    }
                    Some(Value::from(format!(
                        "{} > {}",
                        title.to_text(),
                        breadcrumb.prop("label").to_text()
                    )))
                });
            }
            title
        });
    }
    None
}

pub fn populate_full_title(args: FieldHookArgs) -> Option<Value> {
    generate_full_title(
        args.data
            .prop("breadcrumbs")
            .truthy_or(args.original_doc.prop("breadcrumbs"))
            .as_ref(),
    )
}
