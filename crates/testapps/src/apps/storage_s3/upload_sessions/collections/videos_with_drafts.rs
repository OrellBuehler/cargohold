use cargohold::{
    AccessArgs, Collection, CollectionVersions, Error, Result, Upload, ValidateArgs, Validity,
    document,
    js::{Header, Js},
    text,
};

use crate::apps::storage_s3::upload_sessions::collections::videos;

// Not ported yet: storage-s3/upload-sessions/collections/VideosWithDrafts.ts:11
//
// (value, options) => {
//   const { _status } = (options.siblingData ?? {}) as { _status?: string }
//
//   if (_status === 'published' && value?.startsWith(draftOnlyTitlePrefix)) {
//     return `Remove "${draftOnlyTitlePrefix}" from the title before publishing.`
//   }
//
//   return text(value, options)
// }
fn validate_title(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "storage-s3/upload-sessions/collections/VideosWithDrafts.ts:11",
    ))
}

pub fn videos_with_drafts() -> Collection {
    Collection::new("videos-with-drafts")
        .create_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.header("x-disallow-create").is("true")
        })
        .read_access(|_| true)
        .update_access(|args: AccessArgs| {
            args.req.user.is_some() && !args.req.headers.header("x-disallow-update").is("true")
        })
        .before_change(videos::videos_before_change)
        .field(text("title").required().validate(validate_title))
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
            ),
        )
        .versions(CollectionVersions::new().drafts(true))
}
