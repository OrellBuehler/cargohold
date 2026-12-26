use cargohold::{
    AccessArgs, AfterChangeArgs, BeforeChangeArgs, BeforeDeleteArgs, Collection, Document, Upload,
    text,
};

pub fn transformer_media() -> Collection {
    Collection::new("transformer-media")
        .read_access(transformer_media_read_access)
        .field(text("prefix"))
        .after_change(transformer_media_after_change)
        .before_change(transformer_media_before_change)
        .before_delete(transformer_media_before_delete)
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn transformer_media_read_access(args: AccessArgs) -> bool {
    let is_transform = args.req.is_file_transform;
    let header = match is_transform {
        true => "x-deny-transform-read",
        false => "x-deny-plain-read",
    };
    if args.req.headers.contains_key(header) {
        return false;
    }
    !is_transform || args.req.user.is_some()
}

fn transformer_media_after_change(_: AfterChangeArgs) -> Option<Document> {
    None
}

fn transformer_media_before_change(args: BeforeChangeArgs) -> Option<Document> {
    Some(args.data)
}

fn transformer_media_before_delete(_: BeforeDeleteArgs) {}
