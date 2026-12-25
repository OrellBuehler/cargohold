use std::{
    future::poll_fn,
    io,
    path::Path,
    pin::Pin,
    task::{Context, Poll, ready},
};

use bytes::Bytes;
use cargohold_contracts::{Body, ByteRange, ByteStream, File, FileSource, Function, Result};
use futures_core::Stream;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, ReadBuf, Take};

use crate::{content::temp_path, plan::contract_error};

const CHUNK: usize = 64 * 1024;

struct Once(Option<Bytes>);

impl Stream for Once {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(self.0.take().map(Ok))
    }
}

pub enum Chunks {
    Once(Option<Bytes>),
    Stream(ByteStream),
}

impl From<Body> for Chunks {
    fn from(body: Body) -> Self {
        match body {
            Body::Empty => Self::Once(None),
            Body::Bytes(bytes) => Self::Once(Some(bytes)),
            Body::Stream(stream) => Self::Stream(stream),
        }
    }
}

impl Chunks {
    pub fn poll_next(&mut self, context: &mut Context<'_>) -> Poll<Result<Option<Bytes>>> {
        match self {
            Self::Once(bytes) => Poll::Ready(Ok(bytes.take())),
            Self::Stream(stream) => stream.as_mut().poll_next(context).map(Option::transpose),
        }
    }

    pub async fn next(&mut self) -> Result<Option<Bytes>> {
        poll_fn(|context| self.poll_next(context)).await
    }
}

struct FileStream {
    file: Take<tokio::fs::File>,
    chunk: Box<[u8]>,
}

impl Stream for FileStream {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.file.limit() == 0 {
            return Poll::Ready(None);
        }
        let Self { file, chunk } = &mut *self;
        let mut buffer = ReadBuf::new(chunk);
        ready!(Pin::new(file).poll_read(context, &mut buffer))?;
        Poll::Ready(Some(if buffer.filled().is_empty() {
            Err(io::Error::from(io::ErrorKind::UnexpectedEof).into())
        } else {
            Ok(Bytes::copy_from_slice(buffer.filled()))
        }))
    }
}

pub async fn read_file(path: &Path, start: u64, length: u64) -> Result<ByteStream> {
    let mut file = tokio::fs::File::open(path).await?;
    file.seek(io::SeekFrom::Start(start)).await?;
    Ok(Box::pin(FileStream {
        file: file.take(length),
        chunk: vec![0; CHUNK].into(),
    }))
}

fn bounds(range: Option<ByteRange>, size: u64) -> Result<(u64, u64)> {
    let Some(ByteRange { start, end }) = range else {
        return Ok((0, size));
    };
    if start > size {
        return Err(contract_error(format!(
            "startByte {start} is past the end of the file ({size} bytes)."
        )));
    }
    let end = end.map_or(size, |end| end.saturating_add(1).min(size));
    Ok((start, end.max(start)))
}

pub fn source_of(file: &File) -> FileSource {
    let path = temp_path(file).filter(|_| file.data.is_empty());
    let path = path.map(Path::to_path_buf);
    let data = file.data.clone();
    let size = match path {
        Some(_) => file.size,
        None => data.len() as u64,
    };
    let open = move |range: Option<ByteRange>| {
        let (path, data) = (path.clone(), data.clone());
        async move {
            let (start, end) = bounds(range, size)?;
            match path {
                Some(path) => read_file(&path, start, end - start).await,
                None => {
                    let bytes = data.slice(start as usize..end as usize);
                    Ok(Box::pin(Once(Some(bytes))) as ByteStream)
                }
            }
        }
    };
    let (name, mime_type) = (file.name.as_str(), file.mimetype.as_str());
    FileSource::new(name, mime_type, size, Function::new(open))
}
