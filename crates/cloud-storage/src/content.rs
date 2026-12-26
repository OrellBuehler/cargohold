use cargohold_contracts::{FileContent, Result};
use cargohold_files::Payload;

pub async fn size_of(content: &FileContent) -> Result<u64> {
    Ok(match content {
        FileContent::Bytes(bytes) => bytes.len() as u64,
        FileContent::Path(path) => tokio::fs::metadata(path).await?.len(),
    })
}

pub fn part(content: &FileContent, start: u64, length: u64) -> Payload {
    match content {
        FileContent::Bytes(bytes) => {
            let start = start as usize;
            bytes.slice(start..start + length as usize).into()
        }
        FileContent::Path(path) => Payload::File {
            path: path.clone(),
            start,
            length,
        },
    }
}
