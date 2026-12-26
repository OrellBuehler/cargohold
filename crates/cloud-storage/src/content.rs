use cargohold_contracts::{Error, FileContent, Result};
use cargohold_files::Payload;
use tokio::task::JoinSet;

const AT_ONCE: usize = 4;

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

#[derive(Clone, Copy)]
pub struct Piece {
    pub length: u64,
    pub number: u64,
    pub start: u64,
}

pub async fn in_pieces<T, F>(size: u64, length: u64, run: impl Fn(Piece) -> F) -> Result<Vec<T>>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    let mut running = JoinSet::new();
    let mut done = Vec::new();
    for (start, number) in (0..size).step_by(length as usize).zip(1..) {
        if running.len() == AT_ONCE
            && let Some(result) = running.join_next().await
        {
            done.push(result??);
        }
        let result = run(Piece {
            length: length.min(size - start),
            number,
            start,
        });
        running.spawn(async move { Ok::<_, Error>((number, result.await?)) });
    }
    while let Some(result) = running.join_next().await {
        done.push(result??);
    }
    done.sort_by_key(|(number, _)| *number);
    Ok(done.into_iter().map(|(_, result)| result).collect())
}
