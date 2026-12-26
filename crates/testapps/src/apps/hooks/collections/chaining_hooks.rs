use cargohold::{
    Collection, Document, ReadHookArgs,
    js::{Js, Prop},
    text,
};

fn append_text_hook(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    let text = format!("{}!", doc.prop("text").to_text());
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
