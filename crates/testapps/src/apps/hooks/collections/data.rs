use cargohold::{
    AfterChangeArgs, AfterOperationArgs, BeforeChangeArgs, BeforeOperationArgs, Collection,
    FieldHookArgs, OperationResult, ReadHookArgs, Value, json, text,
};

pub fn data_hooks() -> Collection {
    Collection::new("data-hooks")
        .read_access(|_| true)
        .create_access(|_| true)
        .delete_access(|_| true)
        .update_access(|_| true)
        .before_operation(data_hooks_before_operation)
        .before_change(data_hooks_before_change)
        .after_change(data_hooks_after_change)
        .before_read(data_hooks_before_read)
        .after_read(data_hooks_after_read)
        .after_operation(data_hooks_after_operation)
        .field(
            text("field_collectionAndField")
                .before_change(field_collection_and_field_before_change)
                .after_read(field_collection_and_field_after_read),
        )
        .field(text("collection_beforeOperation_collection"))
        .field(text("collection_beforeChange_collection"))
        .field(text("collection_afterChange_collection"))
        .field(text("collection_beforeRead_collection"))
        .field(text("collection_afterRead_collection"))
        .field(text("collection_afterOperation_collection"))
        .versions(false)
}

fn data_hooks_before_operation(args: BeforeOperationArgs) {
    let entity = stringify(json!(args.entity));
    let context = &args.req.context;
    context.set("collection_beforeOperation_collection", entity);
}

fn data_hooks_before_change(args: BeforeChangeArgs) {
    let collection = stringify(json!(args.collection));
    let context = &args.req.context;
    context.set("collection_beforeChange_collection", collection);
}

fn data_hooks_after_change(args: AfterChangeArgs) {
    let collection = stringify(json!(args.collection));
    let context = &args.req.context;
    context.set("collection_afterChange_collection", collection);
}

fn data_hooks_before_read(args: ReadHookArgs) {
    let collection = stringify(json!(args.collection));
    let context = &args.req.context;
    context.set("collection_beforeRead_collection", collection);
}

fn data_hooks_after_read(args: ReadHookArgs) {
    let collection = stringify(json!(args.collection));
    let context = &args.req.context;
    context.set("collection_afterRead_collection", collection);
}

fn data_hooks_after_operation(args: AfterOperationArgs) -> OperationResult {
    let collection = stringify(json!(args.collection));
    let context = &args.req.context;
    context.set("collection_afterOperation_collection", collection);
    let mut result = args.result;
    if let OperationResult::Document(doc) = &mut result {
        let values = context.to_document().into_iter();
        doc.extend(values.filter(|(key, _)| key.starts_with("collection_")));
    }
    result
}

fn field_collection_and_field_before_change(args: FieldHookArgs) -> Option<Value> {
    let text = format!(
        "{}{}",
        stringify(json!(args.entity)),
        stringify(json!(args.field))
    );
    let context = &args.req.context;
    context.set("field_beforeChange_CollectionAndField", text);
    args.value
}

fn field_collection_and_field_after_read(args: FieldHookArgs) -> Value {
    let before = args
        .req
        .context
        .get("field_beforeChange_CollectionAndField");
    let before = before.as_ref().and_then(Value::as_str);
    let before = before.unwrap_or("undefined");
    format!(
        "{before}{}{}",
        stringify(json!(args.entity)),
        stringify(json!(args.field))
    )
    .into()
}

pub fn stringify(value: Value) -> String {
    without_functions(value).to_string()
}

fn without_functions(value: Value) -> Value {
    let is_function = |value: &Value| value.get("$function").is_some();
    match value {
        Value::Object(object) => {
            let entries = object.into_iter().filter(|(_, value)| !is_function(value));
            let entries = entries.map(|(key, value)| (key, without_functions(value)));
            Value::Object(entries.collect())
        }
        Value::Array(items) => {
            let items = items.into_iter().map(|item| match is_function(&item) {
                true => Value::Null,
                false => without_functions(item),
            });
            Value::Array(items.collect())
        }
        value => value,
    }
}
