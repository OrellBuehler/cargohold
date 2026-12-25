use cargohold::{AccessArgs, Collection, Upload, document, text};

pub fn videos_missing_container() -> Collection {
    Collection::new("videos-missing-container")
        .create_access(|args: AccessArgs| args.req.user.is_some())
        .read_access(|_| true)
        .update_access(|args: AccessArgs| args.req.user.is_some())
        .field(text("title").required())
        .upload(
            Upload::new()
                .allow_restricted_file_types(true)
                .disable_local_storage(true)
                .transfer(
                    document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
                ),
        )
        .versions(false)
}
