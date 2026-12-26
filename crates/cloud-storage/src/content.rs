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

pub async fn each<I, T, F>(
    items: impl IntoIterator<Item = I>,
    at_once: usize,
    run: impl Fn(I) -> F,
) -> Result<Vec<T>>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    let mut running = JoinSet::new();
    let mut done = Vec::new();
    let mut failure = None;
    let mut items = items.into_iter().enumerate();
    loop {
        while failure.is_none()
            && running.len() < at_once
            && let Some((index, item)) = items.next()
        {
            let result = run(item);
            running.spawn(async move { Ok::<_, Error>((index, result.await?)) });
        }
        match running.join_next().await {
            Some(Ok(Ok(result))) => done.push(result),
            Some(Ok(Err(cause))) => failure = failure.or(Some(cause)),
            Some(Err(cause)) => failure = failure.or(Some(cause.into())),
            None => break,
        }
    }
    if let Some(cause) = failure {
        return Err(cause);
    }
    done.sort_by_key(|(index, _)| *index);
    Ok(done.into_iter().map(|(_, result)| result).collect())
}

pub async fn in_pieces<T, F>(size: u64, length: u64, run: impl Fn(Piece) -> F) -> Result<Vec<T>>
where
    T: Send + 'static,
    F: Future<Output = Result<T>> + Send + 'static,
{
    let pieces = (0..size).step_by(length as usize).zip(1..);
    let pieces = pieces.map(|(start, number)| Piece {
        length: length.min(size - start),
        number,
        start,
    });
    each(pieces, AT_ONCE, run).await
}
