use cargohold::{AccessArgs, Collection, Upload, document, text};

pub fn videos_small_segments() -> Collection {
    Collection::new("videos-small-segments")
        .create_access(|args: AccessArgs| args.req.user.is_some())
        .read_access(|_| true)
        .update_access(|args: AccessArgs| args.req.user.is_some())
        .field(text("title").required())
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 1048576, "preferredSegmentSize": 65536 },
            ),
        )
        .versions(false)
}
