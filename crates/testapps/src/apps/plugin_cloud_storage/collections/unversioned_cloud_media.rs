use cargohold::{AfterChangeArgs, Collection, Document, Error, Result};

pub fn unversioned_cloud_media() -> Collection {
    Collection::new("unversioned-cloud-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .after_change(unversioned_cloud_media_after_change)
        .upload(true)
        .versions(false)
}

// Not ported yet: plugin-cloud-storage/collections/UnversionedCloudMedia.ts:12
//
// () => {
//   if (versionedCloudFailure.afterChange) {
//     throw new Error('Cloud test afterChange failed')
//   }
// }
fn unversioned_cloud_media_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "plugin-cloud-storage/collections/UnversionedCloudMedia.ts:12",
    ))
}
