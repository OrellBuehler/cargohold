use std::collections::BTreeSet;

use cargohold_contracts::{File, Req, Response, Result};
use tracing::error;

pub async fn remove_temp_files(req: &Req, file: Option<&File>) {
    let given = req.file.as_deref().into_iter().chain(file);
    let paths: BTreeSet<_> = given
        .chain(req.files.values().flatten())
        .filter(|file| req.cms.config.upload.use_temp_files || file.upload_reference.is_some())
        .filter_map(|file| file.temp_file_path.as_deref())
        .filter(|path| !path.as_os_str().is_empty())
        .collect();
    for path in paths {
        if let Err(cause) = tokio::fs::remove_file(path).await {
            error!("Failed to remove a temporary file: {cause}");
        }
    }
}

pub(crate) async fn without_temp_files(
    req: Req,
    response: impl Future<Output = Result<Response>>,
) -> Result<Response> {
    let response = response.await;
    remove_temp_files(&req, None).await;
    response
}
