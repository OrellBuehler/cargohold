use std::{env, path::Path};

use cargohold::{File, Result, file_at};

pub async fn test_file(path: &str) -> Result<File> {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/../../compat/.payload");
    let payload = env::var("PAYLOAD_CHECKOUT").unwrap_or_else(|_| own.into());
    file_at(Path::new(&payload).join("test").join(path)).await
}
