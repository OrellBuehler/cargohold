use cargohold::{BeforeChangeArgs, Collection, Document, text};

pub fn before_change_hooks() -> Collection {
    Collection::new("before-change-hooks")
        .before_change(before_change_hooks_before_change)
        .field(text("title").label("Title").required())
        .versions(false)
}

fn before_change_hooks_before_change(args: BeforeChangeArgs) -> Document {
    let mut data = args.data;
    data.insert("title".into(), "hi from hook".into());
    data
}
