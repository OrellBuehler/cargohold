use std::{
    mem,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU8, Ordering},
    },
    task::{Context, Poll, ready},
};

use bytes::{Bytes, BytesMut};
use cargohold_contracts::{
    Body, ByteRange, ByteStream, Error, File, FileSource, Function, Req, Response, Result,
    SanitizedCollection, Upload, UploadHandlerArgs, Value,
};
use futures_core::Stream;
use http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE},
};
use tokio::{io::AsyncWriteExt, sync::OnceCell};
use tracing::error;

use crate::{
    checks::{Boxes, check_with_boxes, is_box_type},
    content::Content,
    detect::detect,
    fetch::fetch_trusted,
    instructions::temp_directory,
    plan::contract_error,
    received::{can_check_by_ranges, provider_reference},
    signed::uuid,
    source::Chunks,
};

fn bad_request(message: &str) -> Error {
    Error::api(message, StatusCode::BAD_REQUEST)
}

fn unreadable() -> Error {
    bad_request("Uploaded source is not readable.")
}

fn wrong_size() -> Error {
    bad_request("Uploaded source size does not match the declared size.")
}

pub struct TempFile(PathBuf);

impl TempFile {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn keep(mut self) -> PathBuf {
        mem::take(&mut self.0)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if self.0.as_os_str().is_empty() {
            return;
        }
        let removed = std::fs::remove_file(&self.0);
        if let Err(cause) = removed.or_else(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(error),
        }) {
            error!("Failed to remove a temporary file: {cause}");
        }
    }
}

pub struct Downloaded {
    pub mime_type: Option<String>,
    pub file: TempFile,
}

impl Downloaded {
    pub fn complete(&self, file: File) -> File {
        File {
            data: Bytes::new(),
            mimetype: self.mime_type.clone().unwrap_or(file.mimetype),
            temp_file_path: Some(self.file.0.clone()),
            ..file
        }
    }
}

#[derive(Default)]
pub struct Downloads {
    cleaned: Mutex<Vec<TempFile>>,
    downloaded: OnceCell<Downloaded>,
}

impl Downloads {
    pub async fn get(&self, upload: &ProviderUpload) -> Result<&Downloaded> {
        let download = || upload.download();
        self.downloaded.get_or_try_init(download).await
    }

    pub fn keep(&self, file: TempFile) {
        let mut cleaned = self.cleaned.lock().unwrap_or_else(PoisonError::into_inner);
        cleaned.push(file);
    }
}

#[derive(Clone)]
pub struct ProviderUpload {
    pub req: Req,
    pub collection: Arc<SanitizedCollection>,
    pub filename: String,
    pub reference: Value,
    pub size: u64,
}

fn header(response: &Response, name: http::HeaderName) -> Option<&str> {
    let text = response.headers().get(name)?.to_str().ok()?;
    Some(text).filter(|text| !text.is_empty())
}

pub fn content_type(response: &Response) -> Option<String> {
    header(response, CONTENT_TYPE).map(Into::into)
}

fn content_range(response: &Response) -> Option<(u64, u64, u64)> {
    let range = header(response, CONTENT_RANGE)?.strip_prefix("bytes ")?;
    let (bounds, size) = range.split_once('/')?;
    let (start, last) = bounds.split_once('-')?;
    Some((start.parse().ok()?, last.parse().ok()?, size.parse().ok()?))
}

fn content_length(response: &Response) -> Option<u64> {
    header(response, CONTENT_LENGTH)?.parse().ok()
}

impl ProviderUpload {
    pub fn of(req: &Req, collection: &Arc<SanitizedCollection>, file: &File) -> Option<Self> {
        let reference = provider_reference(file)?;
        let original = file.provider_original.as_ref();
        Some(Self {
            req: req.clone(),
            collection: collection.clone(),
            filename: original
                .map_or(&file.name, |original| &original.filename)
                .clone(),
            reference: reference.clone(),
            size: file.size,
        })
    }

    async fn open(&self, range: Option<(u64, u64)>) -> Result<Response> {
        let range = range.map(|(start, end)| {
            HeaderValue::try_from(format!("bytes={start}-{}", end.saturating_sub(1)))
        });
        let range = range.transpose()?;
        let req = match &range {
            None => self.req.clone(),
            Some(range) => {
                let mut headers = HeaderMap::clone(&self.req.headers);
                headers.insert(RANGE, range.clone());
                self.req.with(|parts| parts.headers = headers.into())
            }
        };
        let handlers = self.collection.upload.get().map(|upload| &upload.handlers);
        let mut response = None;
        let mut failure = None;
        for handler in handlers.into_iter().flatten() {
            let args = UploadHandlerArgs {
                req: req.clone(),
                doc: None,
                collection: self.collection.slug.clone(),
                filename: self.filename.clone(),
                prefix: None,
                is_original: false,
                transform: false,
                upload_reference: Some(self.reference.clone()),
            };
            match handler.call(args).await {
                Ok(None) => {}
                Ok(answer) => {
                    response = answer;
                    break;
                }
                Err(cause) => failure = Some(cause),
            }
        }
        let Some(mut response) = response else {
            if let Some(failure) = failure {
                error!("{failure}");
            }
            return Err(Error::internal(
                "Expected response from the upload handler.",
            ));
        };
        if response.status().is_redirection()
            && let Some(location) = header(&response, LOCATION)
        {
            let headers = HeaderMap::from_iter(range.map(|range| (RANGE, range)));
            response = fetch_trusted(location, headers).await?;
        }
        match response.status().is_success() {
            true => Ok(response),
            false => Err(unreadable()),
        }
    }

    pub async fn start(&self, length: u64) -> Result<(Option<String>, Bytes)> {
        let range = (self.size > 0).then_some((0, length));
        let response = self.open(range).await?;
        let size = match response.status() {
            StatusCode::PARTIAL_CONTENT => content_range(&response).map(|(.., size)| size),
            _ => content_length(&response),
        };
        if size != Some(self.size) {
            return Err(wrong_size());
        }
        let mime_type = content_type(&response);
        let mut start = BytesMut::new();
        let mut chunks = Chunks::from(response.into_body());
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        while start.len() < length
            && let Some(mut chunk) = chunks.next().await?
        {
            chunk.truncate(length - start.len());
            start.extend_from_slice(&chunk);
        }
        Ok((mime_type, start.freeze()))
    }

    pub async fn check(&self) -> Result<()> {
        let (_, start) = self.start(1).await?;
        match self.size > 0 && start.is_empty() {
            true => Err(unreadable()),
            false => Ok(()),
        }
    }

    pub async fn download(&self) -> Result<Downloaded> {
        let response = self.open(None).await?;
        if matches!(response.body(), Body::Empty) && self.size > 0 {
            return Err(Error::internal(
                "Expected a response body from the upload handler.",
            ));
        }
        let mime_type = content_type(&response);
        let directory = temp_directory(&self.req);
        tokio::fs::create_dir_all(&directory).await?;
        let path = directory.join(format!("payload-client-upload-{}", uuid()?));
        let mut output = tokio::fs::File::create_new(&path).await?;
        let file = TempFile(path);
        let mut size = 0;
        let mut chunks = Chunks::from(response.into_body());
        while let Some(chunk) = chunks.next().await? {
            size += chunk.len() as u64;
            if size > self.size {
                return Err(wrong_size());
            }
            output.write_all(&chunk).await?;
        }
        output.flush().await?;
        match size == self.size {
            true => Ok(Downloaded { mime_type, file }),
            false => Err(wrong_size()),
        }
    }
}

const BOX_READS: usize = 32;
const SAMPLE: u64 = 4100;
const UNKNOWN: u8 = 0;
const HONORED: u8 = 1;
const IGNORED: u8 = 2;

#[derive(Default)]
struct State {
    ranges: AtomicU8,
    mime_type: OnceCell<Option<String>>,
}

impl State {
    fn ranges(&self) -> u8 {
        self.ranges.load(Ordering::Relaxed)
    }

    fn settle(&self, ranges: u8) {
        let _ = self
            .ranges
            .compare_exchange(UNKNOWN, ranges, Ordering::Relaxed, Ordering::Relaxed);
    }
}

pub struct RangedSource {
    pub source: FileSource,
    state: Arc<State>,
}

impl RangedSource {
    pub async fn checked(
        provider: ProviderUpload,
        upload: &Upload,
        file: &File,
    ) -> Result<Option<FileSource>> {
        let ranged = Self::new(provider, &file.name, &file.mimetype);
        let sample = ByteRange {
            start: 0,
            end: Some(SAMPLE - 1),
        };
        let start = ranged.source.read(Some(sample)).await?;
        let mime_type = ranged.mime_type();
        if ranged.ignores_ranges() || mime_type.is_some_and(|given| given != file.mimetype) {
            return Ok(None);
        }
        let content = Content::from(start.clone());
        let Some(detected) = detect(&content)? else {
            return Ok(None);
        };
        if !can_check_by_ranges(&file.name, detected.mime_type)? {
            return Ok(None);
        }
        let mut are_boxes_valid = None;
        if is_box_type(detected.mime_type) {
            are_boxes_valid = has_valid_boxes(&ranged.source, &start).await?;
            if are_boxes_valid.is_none() {
                return Ok(None);
            }
        }
        check_with_boxes(
            upload,
            &content,
            &file.name,
            &file.mimetype,
            are_boxes_valid,
        )?;
        Ok(Some(ranged.source))
    }

    pub fn new(upload: ProviderUpload, name: &str, mime_type: &str) -> Self {
        let state = Arc::new(State::default());
        let size = upload.size;
        let shared = state.clone();
        let open = move |range: Option<ByteRange>| {
            let (upload, state) = (upload.clone(), shared.clone());
            async move { open_range(&upload, state, range).await }
        };
        Self {
            source: FileSource::new(name, mime_type, size, Function::new(open)),
            state,
        }
    }

    pub fn ignores_ranges(&self) -> bool {
        self.state.ranges() == IGNORED
    }

    pub fn mime_type(&self) -> Option<&str> {
        self.state.mime_type.get()?.as_deref()
    }
}

async fn has_valid_boxes(source: &FileSource, start: &Bytes) -> Result<Option<bool>> {
    let mut boxes = Boxes::new(source.size);
    let mut reads = 0;
    loop {
        let (from, length) = match boxes.next_header() {
            Ok(header) => header,
            Err(is_valid) => return Ok(Some(is_valid)),
        };
        let end = from + length;
        let header = match start.get(from as usize..end as usize) {
            Some(header) => Bytes::copy_from_slice(header),
            None if reads == BOX_READS => return Ok(None),
            None => {
                reads += 1;
                let range = ByteRange {
                    start: from,
                    end: Some(end - 1),
                };
                source.read(Some(range)).await?
            }
        };
        boxes.read(&header);
    }
}

async fn open_range(
    upload: &ProviderUpload,
    state: Arc<State>,
    range: Option<ByteRange>,
) -> Result<ByteStream> {
    let size = upload.size;
    let (start, end) = match range {
        None => (0, size),
        Some(ByteRange { start, .. }) if start > size => {
            return Err(contract_error(format!(
                "startByte {start} is past the end of the file ({size} bytes)."
            )));
        }
        Some(ByteRange { start, end }) => {
            let end = end.map_or(size, |end| end.saturating_add(1).min(size));
            (start, end.max(start))
        }
    };
    if start == end {
        return Ok(Box::pin(Window::empty()));
    }
    let response = upload.open(Some((start, end))).await?;
    let _ = state.mime_type.set(content_type(&response));
    let is_partial = response.status() == StatusCode::PARTIAL_CONTENT;
    let is_all = start == 0 && end == size;
    let length = end - start;
    let sent = content_range(&response);
    let is_wider = is_partial
        && start == 0
        && sent.is_some_and(|(from, last, total)| {
            from == 0 && last >= end && last < size && total == size
        });
    let is_expected = match is_partial {
        true => sent == Some((start, end - 1, size)),
        false => {
            response.status() == StatusCode::OK
                && content_length(&response).is_none_or(|length| length == size)
        }
    };
    let is_unknown = state.ranges() == UNKNOWN;
    if is_wider && is_unknown {
        state.settle(IGNORED);
    } else if !is_expected {
        return Err(unreadable());
    }
    let mut chunks = Chunks::from(response.into_body());
    if is_partial && is_unknown && start > 0 {
        let mut held = BytesMut::new();
        while held.len() as u64 <= size
            && let Some(chunk) = chunks.next().await?
        {
            held.extend_from_slice(&chunk);
        }
        let held = held.freeze();
        let is_whole = held.len() as u64 > length;
        state.settle(if is_whole { IGNORED } else { HONORED });
        let skipped = if is_whole { start } else { 0 };
        let window = Window {
            chunks: Chunks::from(Body::Bytes(held)),
            after: After::Nothing,
            left: length,
            skipped,
            state,
        };
        return Ok(Box::pin(window));
    }
    let is_whole = !is_partial || state.ranges() == IGNORED;
    if is_whole && !is_all {
        state.settle(IGNORED);
    }
    Ok(Box::pin(Window {
        chunks,
        after: match start {
            _ if !is_partial || is_whole || is_all => After::Nothing,
            0 => After::Settle,
            _ => After::Fail,
        },
        left: length,
        skipped: if is_whole { start } else { 0 },
        state,
    }))
}

#[derive(Clone, Copy, PartialEq)]
enum After {
    Fail,
    Nothing,
    Settle,
}

struct Window {
    after: After,
    chunks: Chunks,
    left: u64,
    skipped: u64,
    state: Arc<State>,
}

impl Window {
    fn empty() -> Self {
        Self {
            after: After::Nothing,
            chunks: Chunks::Once(None),
            left: 0,
            skipped: 0,
            state: Arc::default(),
        }
    }
}

impl Stream for Window {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            if self.left == 0 && self.after == After::Nothing {
                return Poll::Ready(None);
            }
            let Some(mut chunk) = ready!(self.chunks.poll_next(context)?) else {
                let after = mem::replace(&mut self.after, After::Nothing);
                if mem::take(&mut self.left) > 0 {
                    return Poll::Ready(Some(Err(unreadable())));
                }
                if after == After::Settle {
                    self.state.settle(HONORED);
                }
                return Poll::Ready(None);
            };
            let skipped = self.skipped.min(chunk.len() as u64);
            self.skipped -= skipped;
            let mut chunk = chunk.split_off(skipped as usize);
            if chunk.is_empty() {
                continue;
            }
            if chunk.len() as u64 > self.left {
                match mem::replace(&mut self.after, After::Nothing) {
                    After::Fail => {
                        self.left = 0;
                        return Poll::Ready(Some(Err(unreadable())));
                    }
                    After::Settle => self.state.settle(IGNORED),
                    After::Nothing => {}
                }
                chunk.truncate(self.left as usize);
            }
            self.left -= chunk.len() as u64;
            if chunk.is_empty() {
                continue;
            }
            return Poll::Ready(Some(Ok(chunk)));
        }
    }
}
