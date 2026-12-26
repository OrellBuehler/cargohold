use cargohold::{AccessArgs, Collection, Function, Response, Upload, text};

use crate::apps::upload_dynamic::collections::dynamic_media;

pub fn restricted_dynamic_media() -> Collection {
    Collection::new("restricted-dynamic-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|args: AccessArgs| !args.req.is_file_transform || args.req.user.is_some())
        .update_access(|_| true)
        .field(text("alt"))
        .upload(
            Upload::new()
                .handlers([Function::<_, Option<Response>>::new(
                    dynamic_media::dynamic_media_handlers,
                )])
                .static_dir("restricted-dynamic-media")
                .mime_types(["image/*"]),
        )
}
