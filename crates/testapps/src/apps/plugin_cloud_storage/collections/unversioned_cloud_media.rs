use cargohold::{AfterChangeArgs, Collection, Document, Result};

pub fn unversioned_cloud_media() -> Collection {
    Collection::new("unversioned-cloud-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .after_change(unversioned_cloud_media_after_change)
        .upload(true)
        .versions(false)
}

fn unversioned_cloud_media_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Ok(None)
}
