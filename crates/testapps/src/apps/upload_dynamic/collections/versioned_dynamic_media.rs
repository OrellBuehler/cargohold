use cargohold::{AccessArgs, Collection, CollectionVersions, Function, Response, Upload, text};

use crate::apps::upload_dynamic::collections::dynamic_media;

pub fn versioned_dynamic_media() -> Collection {
    Collection::new("versioned-dynamic-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|args: AccessArgs| !args.req.is_file_transform || args.req.user.is_some())
        .update_access(|_| true)
        .read_versions_access(|_| true)
        .field(text("alt").localized())
        .upload(
            Upload::new()
                .handlers([Function::<_, Option<Response>>::new(
                    dynamic_media::dynamic_media_handlers,
                )])
                .static_dir("versioned-dynamic-media"),
        )
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
}
