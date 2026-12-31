use cargohold::{
    AfterErrorArgs, AfterErrorResult, Document, Result, Value,
    js::{Assign, ErrorPart, Js, Prop, join_lists, run},
    json,
};

fn fault_of(error: Option<&Value>) -> Option<Value> {
    let mut current: Option<Value> = error.cloned();
    let mut left: Option<Value> = Some(json!(4));
    while left.to_number() > 0.0 && !current.is_null() && current.type_of() == "object" {
        let source = current.clone();
        if source.prop("code").type_of() == "string" {
            return current;
        }
        current = source.prop("cause").cloned();
        left = (left.to_number() - 1.0).to_json();
    }
    Some(Value::Null)
}

pub fn messages_of(error: Option<&Value>) -> Option<Value> {
    if !error.is_truthy() {
        return Some(json!([]));
    }
    Some(join_lists([
        Some(json!([error.prop("message").cloned()])),
        messages_of(error.prop("cause")),
    ]))
}

pub async fn remember_error(args: AfterErrorArgs) -> Result<Option<AfterErrorResult>> {
    let found = run(|| {
        let source = args.error.error_value().defined_or(json!({}));
        if source.prop("status").type_of() == "number" && source.prop("status").to_number() < 500.0
        {
            return None;
        }
        if source.prop("name").is("LockedError") && source.prop("cause").is_truthy() {
            source.prop("cause").cloned()
        } else {
            args.error.error_value()
        }
    });
    if found.is_undefined() {
        return Ok(None);
    }
    args.req
        .cms
        .kv
        .set(
            "last-error",
            Value::from(
                Document::new()
                    .with(
                        "code",
                        fault_of(found.as_ref())
                            .prop("code")
                            .defined_or(Value::Null),
                    )
                    .with(
                        "collection",
                        args.collection
                            .as_ref()
                            .map(|own| &own.slug)
                            .defined_or(Value::Null),
                    )
                    .with("message", found.prop("message"))
                    .with("name", found.prop("name")),
            ),
        )
        .await?;
    Ok(None)
}
