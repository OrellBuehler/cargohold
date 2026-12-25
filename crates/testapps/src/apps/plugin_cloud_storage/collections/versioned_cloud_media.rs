use cargohold::{AfterChangeArgs, Collection, CollectionVersions, Document, Error, Result, text};

pub fn versioned_cloud_media() -> Collection {
    Collection::new("versioned-cloud-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("storageMarker"))
        .after_change(versioned_cloud_media_after_change)
        .upload(true)
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: plugin-cloud-storage/collections/VersionedCloudMedia.ts:17
//
// () => {
//   versionedCloudCalls.afterChanges += 1
//   if (versionedCloudFailure.afterChange) {
//     throw new Error('Cloud test afterChange failed')
//   }
// }
fn versioned_cloud_media_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "plugin-cloud-storage/collections/VersionedCloudMedia.ts:17",
    ))
}
