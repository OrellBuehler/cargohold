use cargohold::{
    AfterChangeArgs, BeforeChangeArgs, BeforeOperationArgs, BeforeValidateArgs, Collection,
    Document, Error, FieldHookArgs, FieldHookOutput, FieldOperation, HookOperation, ReadHookArgs,
    Result, checkbox,
};

pub fn hooks() -> Collection {
    Collection::new("hooks")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .before_operation(hooks_before_operation)
        .before_validate(hooks_before_validate)
        .before_change(hooks_before_change)
        .after_change(hooks_after_change)
        .before_read(hooks_before_read)
        .after_read(hooks_after_read)
        .field(
            checkbox("fieldBeforeValidate").before_validate(field_before_validate_before_validate),
        )
        .field(checkbox("fieldBeforeChange").before_change(field_before_change_before_change))
        .field(checkbox("fieldAfterChange").after_change(field_after_change_after_change))
        .field(checkbox("fieldAfterRead").after_read(field_after_read_after_read))
        .field(checkbox("collectionBeforeValidate"))
        .field(checkbox("collectionBeforeChange"))
        .field(checkbox("collectionAfterChange"))
        .field(checkbox("collectionBeforeRead"))
        .field(checkbox("collectionAfterRead"))
        .versions(false)
}

fn hooks_before_operation(args: BeforeOperationArgs) -> Result<()> {
    let is_write = matches!(
        args.operation,
        HookOperation::Create | HookOperation::Delete | HookOperation::Update
    );
    let has_transactions = args.req.cms.db.name() != "sqlite";
    if has_transactions && is_write && args.req.transaction.is_none() {
        return Err(missing("transactionID is missing in beforeOperation hook"));
    }
    Ok(())
}

fn missing(message: &str) -> Error {
    Error::internal(message).with_name("Error")
}

fn called(mut doc: Document, hook: &str) -> Document {
    doc.insert(hook.into(), true.into());
    doc
}

fn hooks_before_validate(args: BeforeValidateArgs) -> Document {
    called(args.data, "collectionBeforeValidate")
}

fn hooks_before_change(args: BeforeChangeArgs) -> Document {
    called(args.data, "collectionBeforeChange")
}

fn hooks_after_change(args: AfterChangeArgs) -> Result<Document> {
    if args.previous_doc.is_none() {
        return Err(missing("previousDoc is missing in afterChange hook"));
    }
    Ok(called(args.doc, "collectionAfterChange"))
}

fn hooks_before_read(args: ReadHookArgs) -> Document {
    called(args.doc, "collectionBeforeRead")
}

fn hooks_after_read(args: ReadHookArgs) -> Document {
    called(args.doc, "collectionAfterRead")
}

fn field_before_validate_before_validate(_: FieldHookArgs) -> FieldHookOutput {
    FieldHookOutput::value(true).set("fieldBeforeValidate", true)
}

fn field_before_change_before_change(args: FieldHookArgs) -> Result<FieldHookOutput> {
    if args.operation == Some(FieldOperation::Update) {
        if args.previous_value.is_none() {
            return Err(missing("previousValue is missing in beforeChange hook"));
        }
        if args.previous_sibling_doc.is_none() {
            return Err(missing(
                "previousSiblingDoc is missing in beforeChange hook",
            ));
        }
    }
    Ok(FieldHookOutput::value(true).set("fieldBeforeChange", true))
}

fn field_after_change_after_change(args: FieldHookArgs) -> Result<FieldHookOutput> {
    if args.previous_doc.is_none() {
        return Err(missing("previousDoc is missing in afterChange hook"));
    }
    if args.previous_sibling_doc.is_none() {
        return Err(missing("previousSiblingDoc is missing in afterChange hook"));
    }
    Ok(FieldHookOutput::value(true).set("fieldAfterChange", true))
}

fn field_after_read_after_read(_: FieldHookArgs) -> FieldHookOutput {
    FieldHookOutput::value(true).set("fieldAfterRead", true)
}
