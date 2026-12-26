use cargohold::{
    BeforeChangeArgs, Document, Operation, Value,
    js::{Assign, Js, Prop, join_lists},
    json, now_iso,
};

pub fn log_state(mut args: BeforeChangeArgs) -> Option<Document> {
    if args.operation == Operation::Update
        && !args.original_doc.prop("state").is(args.data.prop("state"))
    {
        let value = join_lists([
            args.original_doc.prop("log").truthy_or(json!([])),
            Some(json!([Some(Value::from(
                Document::new()
                    .with("at", now_iso())
                    .with("from", args.original_doc.prop("state"))
                    .with("to", args.data.prop("state"))
            ))])),
        ]);
        args.data.assign("log", value);
    }
    Some(args.data)
}
