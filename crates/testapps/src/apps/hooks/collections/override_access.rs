use cargohold::{Collection, Document, ReadHookArgs, checkbox, text};

pub fn override_access_collection() -> Collection {
    Collection::new("override-access-hooks")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(checkbox("beforeReadCalled"))
        .field(checkbox("beforeReadOverrideAccess"))
        .field(checkbox("afterReadCalled"))
        .field(checkbox("afterReadOverrideAccess"))
        .after_read(override_access_hooks_after_read)
        .before_read(override_access_hooks_before_read)
        .versions(false)
}

fn override_access_hooks_after_read(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    doc.insert("afterReadCalled".into(), true.into());
    doc.insert(
        "afterReadOverrideAccess".into(),
        args.override_access.into(),
    );
    for name in ["beforeReadCalled", "beforeReadOverrideAccess"] {
        match args.req.context.get(name) {
            Some(value) => doc.insert(name.into(), value),
            None => doc.remove(name),
        };
    }
    doc
}

fn override_access_hooks_before_read(args: ReadHookArgs) {
    let context = &args.req.context;
    context.set("beforeReadCalled", true);
    context.set("beforeReadOverrideAccess", args.override_access);
}
