use cargohold::{
    Access, AccessArgs, AfterChangeArgs, Collection, Document, Error, Result, Upload, text,
};

pub fn media() -> Collection {
    Collection::new("file-versioned-media")
        .create_access(|_| true)
        .read_access(file_versioned_media_read_access)
        .read_versions_access(file_versioned_media_read_versions_access)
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

// Not ported yet: file-versioning/collections/Media/index.ts:9
//
// ({ req }) => (req.user ? true : { alt: { not_equals: 'restricted' } })
fn file_versioned_media_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "file-versioning/collections/Media/index.ts:9",
    ))
}

// Not ported yet: file-versioning/collections/Media/index.ts:10
//
// ({ req }) =>
// req.user ? true : { 'version.alt': { not_equals: 'version restricted' } }
fn file_versioned_media_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "file-versioning/collections/Media/index.ts:10",
    ))
}

// Not ported yet: file-versioning/collections/Media/index.ts:17
//
// ({ doc }) => {
//   if (doc.alt === 'reject-after-write') {
//     throw new Error('Rejected after the file and document write')
//   }
//   return doc
// }
fn file_versioned_media_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "file-versioning/collections/Media/index.ts:17",
    ))
}
