use cargohold::{Collection, Document, ReadHookArgs, Value, text};

fn append_text_hook(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    let text = doc
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("undefined");
    let text = format!("{text}!");
    doc.insert("text".into(), text.into());
    doc
}

pub fn chaining_hooks() -> Collection {
    Collection::new("chaining-hooks")
        .after_read(append_text_hook)
        .after_read(append_text_hook)
        .field(text("text"))
        .versions(false)
}
