use cargohold::{
    Document, FieldHookArgs, Global, GlobalAfterChangeArgs, GlobalBeforeValidateArgs,
    GlobalReadHookArgs, Req, Value, json, text,
};

use super::super::collections::data::stringify;

pub fn data_hooks_global() -> Global {
    Global::new("data-hooks-global")
        .read_access(|_| true)
        .update_access(|_| true)
        .before_change(data_hooks_global_before_change)
        .before_read(data_hooks_global_before_read)
        .after_read(data_hooks_global_after_read)
        .after_change(data_hooks_global_after_change)
        .field(
            text("field_globalAndField")
                .before_change(field_global_and_field_before_change)
                .after_read(field_global_and_field_after_read),
        )
        .field(text("global_beforeChange_global"))
        .field(text("global_afterChange_global"))
        .field(text("global_beforeRead_global"))
        .field(text("global_afterRead_global"))
        .versions(false)
}

fn data_hooks_global_before_change(args: GlobalBeforeValidateArgs) {
    let global = stringify(json!(args.global));
    args.req.context.set("global_beforeChange_global", global);
}

fn data_hooks_global_before_read(args: GlobalReadHookArgs) {
    let global = stringify(json!(args.global));
    args.req.context.set("global_beforeRead_global", global);
}

fn data_hooks_global_after_read(args: GlobalReadHookArgs) -> Document {
    let global = stringify(json!(args.global));
    args.req.context.set("global_afterRead_global", global);
    with_global_context(args.doc, &args.req)
}

fn data_hooks_global_after_change(args: GlobalAfterChangeArgs) -> Document {
    let global = stringify(json!(args.global));
    args.req.context.set("global_afterChange_global", global);
    with_global_context(args.doc, &args.req)
}

fn with_global_context(mut doc: Document, req: &Req) -> Document {
    let values = req.context.to_document().into_iter();
    doc.extend(values.filter(|(key, _)| key.starts_with("global_")));
    doc
}

fn field_global_and_field_before_change(args: FieldHookArgs) -> Option<Value> {
    let text = format!(
        "{}{}",
        stringify(json!(args.entity)),
        stringify(json!(args.field))
    );
    let context = &args.req.context;
    context.set("field_beforeChange_GlobalAndField", text);
    args.value
}

fn field_global_and_field_after_read(args: FieldHookArgs) -> Value {
    let context = &args.req.context;
    if let Some(value) = context.get("field_beforeChange_GlobalAndField_override") {
        return value;
    }
    let before = context.get("field_beforeChange_GlobalAndField");
    let before = before.as_ref().and_then(Value::as_str);
    let before = before.unwrap_or("undefined");
    format!(
        "{before}{}{}",
        stringify(json!(args.entity)),
        stringify(json!(args.field))
    )
    .into()
}
