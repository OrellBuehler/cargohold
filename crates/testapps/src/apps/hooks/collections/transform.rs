use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, BeforeChangeArgs, Collection, Document, Error, FieldHookArgs,
    ReadHookArgs, Result, Value, point,
};

pub fn transform_hooks() -> Collection {
    Collection::new("transforms")
        .read_access(|_| true)
        .create_access(|_| true)
        .delete_access(|_| true)
        .update_access(|_| true)
        .field(
            point("transform")
                .before_validate(transform_before_validate)
                .before_change(transform_before_change)
                .after_change(transform_after_change)
                .after_read(transform_after_read),
        )
        .field(
            point("localizedTransform")
                .localized()
                .before_validate(localized_transform_before_validate)
                .before_change(localized_transform_before_change)
                .after_change(localized_transform_after_change)
                .after_read(localized_transform_after_read),
        )
        .before_read(transforms_before_read)
        .before_change(transforms_before_change)
        .after_read(transforms_after_read)
        .after_change(transforms_after_change)
        .after_delete(transforms_after_delete)
        .versions(false)
}

fn transform_before_validate(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn checked(args: FieldHookArgs) -> Result<Option<Value>> {
    match args.value {
        None | Some(Value::Null | Value::Array(_)) => Ok(args.value),
        Some(_) => Err(Error::internal(
            "Field transformAction should convert value to array [x, y] and not { coordinates: [x, y] }",
        )
        .with_name("Error")),
    }
}

fn transform_before_change(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn transform_after_change(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn transform_after_read(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn localized_transform_before_validate(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn localized_transform_before_change(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn localized_transform_after_change(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn localized_transform_after_read(args: FieldHookArgs) -> Result<Option<Value>> {
    checked(args)
}

fn transforms_before_read(args: ReadHookArgs) -> Document {
    args.doc
}

fn transforms_before_change(args: BeforeChangeArgs) -> Document {
    without_coordinates(args.data, "beforeChange")
}

fn without_coordinates(mut doc: Document, name: &str) -> Document {
    let location = doc.get("location").and_then(Value::as_object);
    let is_missing = location.is_none_or(|location| !location.contains_key("coordinates"));
    doc.insert(name.into(), is_missing.into());
    doc
}

fn transforms_after_read(args: ReadHookArgs) -> Document {
    without_coordinates(args.doc, "afterReadHook")
}

fn transforms_after_change(args: AfterChangeArgs) -> Document {
    without_coordinates(args.doc, "afterChangeHook")
}

fn transforms_after_delete(args: AfterDeleteArgs) -> Document {
    without_coordinates(args.doc, "afterDeleteHook")
}
