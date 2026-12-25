use cargohold::{AccessArgs, Collection, Upload, text};

pub fn media() -> Collection {
    Collection::new("media")
        .create_access(|args: AccessArgs| {
            !args.req.headers.contains_key("x-disallow-create")
                && (args.req.user.is_some() || args.req.headers.contains_key("x-public-create"))
        })
        .update_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.contains_key("x-disallow-update")
        })
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .focal_point(true)
                .skip_safe_fetch(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
