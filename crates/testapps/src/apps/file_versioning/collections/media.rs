use cargohold::{
    Access, AccessArgs, AfterChangeArgs, Collection, Document, Error, Result, Upload, field,
    js::{Js, Prop},
    text,
};

pub fn media() -> Collection {
    Collection::new("file-versioned-media")
        .create_access(|_| true)
        .read_access(|args: AccessArgs| {
            if args.req.user.is_some() {
                Access::Allow
            } else {
                Access::Where(field("alt").not_equals("restricted"))
            }
        })
        .read_versions_access(|args: AccessArgs| {
            if args.req.user.is_some() {
                Access::Allow
            } else {
                Access::Where(field("version.alt").not_equals("version restricted"))
            }
        })
        .update_access(|_| true)
        .field(text("alt"))
        .after_change(file_versioned_media_after_change)
        .upload(
            Upload::new()
                .files_required_on_create(false)
                .static_dir("media"),
        )
        .versions(true)
}

fn file_versioned_media_after_change(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.doc.prop("alt").is("reject-after-write") {
        return Err(
            Error::internal("Rejected after the file and document write").with_name("Error"),
        );
    }
    Ok(Some(args.doc))
}
