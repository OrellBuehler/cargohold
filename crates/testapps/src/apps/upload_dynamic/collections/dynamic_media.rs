use cargohold::{AccessArgs, Collection, Function, Response, Upload, UploadHandlerArgs, text};

pub fn dynamic_media() -> Collection {
    Collection::new("dynamic-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|args: AccessArgs| !args.req.is_file_transform || args.req.user.is_some())
        .update_access(|_| true)
        .field(text("alt"))
        .upload(
            Upload::new()
                .handlers([Function::<_, Option<Response>>::new(dynamic_media_handlers)])
                .static_dir("dynamic-media"),
        )
}

pub fn dynamic_media_handlers(_: UploadHandlerArgs) -> Option<Response> {
    None
}
