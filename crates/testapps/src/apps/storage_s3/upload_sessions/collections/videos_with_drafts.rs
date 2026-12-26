use cargohold::{
    AccessArgs, Collection, CollectionVersions, DocumentExt, Result, Upload, ValidateArgs,
    Validity, Value, document,
    js::{Header, Js},
    text,
};
use cargohold_fields::validate_default;

use crate::apps::storage_s3::upload_sessions::collections::videos;

const DRAFT_ONLY_TITLE_PREFIX: &str = "Draft:";

async fn validate_title(args: ValidateArgs) -> Result<Validity> {
    let is_published = args.sibling_data.text("_status") == Some("published");
    let value = args.value.as_ref().and_then(Value::as_str);
    if is_published && value.is_some_and(|value| value.starts_with(DRAFT_ONLY_TITLE_PREFIX)) {
        return Ok(Validity::Invalid(format!(
            "Remove \"{DRAFT_ONLY_TITLE_PREFIX}\" from the title before publishing."
        )));
    }
    validate_default(args).await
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
