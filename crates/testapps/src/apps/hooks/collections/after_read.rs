use cargohold::{Collection, Document, ReadHookArgs, text};

pub fn after_read_collection() -> Collection {
    Collection::new("after-read")
        .after_read(after_read_after_read)
        .after_read(after_read_after_read_2)
        .field(text("title"))
        .versions(false)
}

fn after_read_after_read(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    doc.insert("title".into(), "afterRead".into());
    doc
}

fn after_read_after_read_2(_: ReadHookArgs) {}
