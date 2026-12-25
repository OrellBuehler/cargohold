use std::{
    collections::BTreeMap,
    future::poll_fn,
    mem,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use bytes::{Buf, Bytes, BytesMut};
use cargohold_contracts::{Body, Document, Error, File, Result, SanitizedConfig, Value};
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use serde::Deserialize;
use tokio::{fs, io::AsyncWriteExt};

use crate::query::try_decode;

const HEAD_LIMIT: usize = 16 * 1024;

#[derive(Default)]
pub(crate) struct Form {
    pub payload: Option<String>,
    pub file: Option<String>,
    pub files: BTreeMap<String, Vec<File>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Options {
    abort_on_limit: bool,
    limits: Document,
    preserve_extension: Value,
    preserve_path: bool,
    request_size_limit: i64,
    response_on_limit: String,
    safe_file_names: bool,
    temp_file_dir: PathBuf,
    upload_timeout: u64,
    uri_decode_file_names: bool,
    use_temp_files: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            abort_on_limit: true,
            limits: Document::new(),
            preserve_extension: Value::Null,
            preserve_path: false,
            request_size_limit: 50 * 1024 * 1024,
            response_on_limit: "File size limit has been reached".into(),
            safe_file_names: false,
            temp_file_dir: "tmp".into(),
            upload_timeout: 60_000,
            uri_decode_file_names: false,
            use_temp_files: false,
        }
    }
}

impl Options {
    fn new(config: &SanitizedConfig) -> Result<Self> {
        let mut options = config.body_parser.clone();
        if let Value::Object(upload) = serde_json::to_value(&config.upload)? {
            options.extend(upload);
        }
        Ok(serde_json::from_value(Value::Object(options))?)
    }

    fn limit(&self, name: &str, default: u64) -> u64 {
        self.limits
            .get(name)
            .map_or(default, |limit| limit.as_u64().unwrap_or(u64::MAX))
    }

    fn file_name(&self, name: &str) -> String {
        if name.is_empty() {
            return temp_name();
        }
        let mut units = 0;
        let mut name: String = name
            .chars()
            .take_while(|char| {
                units += char.len_utf16();
                units <= 255
            })
            .collect();
        if self.uri_decode_file_names {
            name = try_decode(&name).unwrap_or_else(|| decode_valid(&name));
        }
        if !self.safe_file_names {
            return name;
        }
        let safe = |text: &str| -> String {
            text.chars()
                .filter(|char| char.is_ascii_alphanumeric() || matches!(char, '_' | '-'))
                .collect()
        };
        let (name, extension) = self.split_extension(&name);
        if extension.is_empty() {
            safe(&name)
        } else {
            format!("{}.{}", safe(&name), safe(&extension))
        }
    }

    fn split_extension(&self, name: &str) -> (String, String) {
        let longest = match &self.preserve_extension {
            Value::Bool(true) => 3,
            Value::Number(longest) => longest.as_u64().unwrap_or(0) as usize,
            _ => 0,
        };
        let Some((stem, extension)) = name.rsplit_once('.').filter(|_| longest > 0) else {
            return (name.into(), String::new());
        };
        let extra = extension.chars().count().saturating_sub(longest);
        if extra == 0 {
            return (stem.into(), extension.into());
        }
        let moved: String = extension.chars().take(extra).collect();
        (
            format!("{stem}.{moved}"),
            extension.chars().skip(extra).collect(),
        )
    }
}

fn decode_valid(name: &str) -> String {
    let mut decoded = String::new();
    let mut rest = name;
    while let Some(at) = rest.find('%') {
        let (text, encoded) = rest.split_at(at);
        decoded += text;
        let length = encoded
            .get(..3)
            .filter(|code| code[1..].bytes().all(|byte| byte.is_ascii_hexdigit()))
            .map_or(0, str::len);
        if length == 0 {
            decoded.truncate(decoded.len() - text.len());
            rest = encoded[1..]
                .find('%')
                .map_or("", |next| &encoded[next + 1..]);
            continue;
        }
        decoded += &try_decode(&encoded[..length]).unwrap_or_default();
        rest = &encoded[length..];
    }
    decoded + rest
}

fn temp_name() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("tmp-{count}-{}", now.as_millis())
}

pub(crate) async fn read_form(
    config: &SanitizedConfig,
    content_type: &str,
    body: Body,
) -> Result<Form> {
    let options = Options::new(config)?;
    let size_limit = u64::try_from(options.request_size_limit)
        .map_err(|_| Error::internal("requestSizeLimit must not be negative"))?;
    if !is_eligible(content_type) {
        return Err(Error::internal("Request is not eligible for file upload"));
    }
    let content_type = ContentType::parse(content_type.as_bytes())
        .filter(|content_type| content_type.essence == "multipart/form-data")
        .ok_or_else(|| Error::internal(format!("Unsupported content type: {content_type}")))?;
    let boundary = content_type
        .params
        .get("boundary")
        .ok_or_else(|| Error::internal("Multipart: Boundary not found"))?;
    let reader = Reader {
        body,
        buffer: BytesMut::from("\r\n"),
        boundary: format!("\r\n--{boundary}").into_bytes(),
        size: 0,
        size_limit,
    };
    let mut temp_files = Vec::new();
    let form = read_parts(reader, &options, &mut temp_files).await;
    if form.is_err() {
        for path in temp_files {
            let _ = fs::remove_file(path).await;
        }
    }
    form
}

async fn read_parts(
    mut reader: Reader,
    options: &Options,
    temp_files: &mut Vec<PathBuf>,
) -> Result<Form> {
    let (mut parts, mut fields, mut files) = (
        options.limit("parts", u64::MAX),
        options.limit("fields", 20),
        options.limit("files", 3),
    );
    let field_limit = options.limit("fieldSize", 1024 * 1024);
    let file_limit = options.limit("fileSize", 20 * 1024 * 1024);
    let mut payload = Field::default();
    let mut file = Field::default();
    let mut form = Form::default();

    reader.skip().await?;
    loop {
        count(&mut parts)?;
        let (head, first) = match reader.head().await? {
            Head::Empty => continue,
            Head::End => break,
            Head::Part(head, first) => (head, first),
        };
        let Some(part) = Part::new(&head, options.preserve_path) else {
            reader.skip().await?;
            continue;
        };
        if part.is_file {
            count(&mut files)?;
            let path = options
                .use_temp_files
                .then(|| options.temp_file_dir.join(temp_name()));
            temp_files.extend(path.clone());
            let field = part.name.clone();
            if let Some(file) =
                read_file(&mut reader, options, part, first, path, file_limit).await?
            {
                form.files.entry(field).or_default().push(file);
            }
            continue;
        }
        count(&mut fields)?;
        let mut value = Vec::new();
        let mut chunk = Some(first);
        while let Some(bytes) = chunk {
            value.extend_from_slice(&bytes);
            if value.len() as u64 >= field_limit && !value.is_empty() {
                return Err(limit_error());
            }
            chunk = reader.piece().await?;
        }
        let target = match part.name.as_str() {
            "_payload" => &mut payload,
            "file" => &mut file,
            _ => continue,
        };
        if let Some(value) = decode(&value, &part.charset) {
            target.add(value);
        }
    }
    while reader.fill().await? {
        reader.buffer.clear();
    }
    form.payload = payload.text();
    form.file = file.text();
    Ok(form)
}

async fn read_file(
    reader: &mut Reader,
    options: &Options,
    part: Part,
    first: Bytes,
    path: Option<PathBuf>,
    limit: u64,
) -> Result<Option<File>> {
    let name = options.file_name(&part.file_name);
    let mimetype = if name.ends_with(".glb") {
        "model/gltf-binary".into()
    } else if name.ends_with(".gltf") {
        "model/gltf+json".into()
    } else {
        part.mimetype
    };
    let mut temp_file = match &path {
        Some(path) => {
            fs::create_dir_all(&options.temp_file_dir).await?;
            Some(fs::File::create_new(path).await?)
        }
        None => None,
    };
    let mut data = BytesMut::new();
    let mut size = 0;
    let mut chunk = Some(first);
    while let Some(mut bytes) = chunk {
        if !bytes.is_empty() {
            let left = usize::try_from(limit - size).unwrap_or(usize::MAX);
            bytes.truncate(left);
            size += bytes.len() as u64;
            match &mut temp_file {
                Some(file) => file.write_all(&bytes).await?,
                None => data.extend_from_slice(&bytes),
            }
            if size == limit {
                if options.abort_on_limit {
                    return Err(too_large(&options.response_on_limit)
                        .with_data(Document::from_iter([("size".into(), size.into())])));
                }
                reader.skip().await?;
                break;
            }
        }
        chunk = if options.upload_timeout == 0 {
            reader.piece().await?
        } else {
            let longest = Duration::from_millis(options.upload_timeout);
            tokio::time::timeout(longest, reader.piece())
                .await
                .map_err(|_| {
                    let field = &part.name;
                    Error::internal(format!("Upload timeout for {field}->{name}, bytes:{size}"))
                })??
        };
    }
    if let Some(file) = &mut temp_file {
        file.flush().await?;
    }
    if part.file_name.is_empty() && size == 0 {
        if let Some(path) = path {
            fs::remove_file(path).await?;
        }
        return Ok(None);
    }
    Ok(Some(File {
        data: data.freeze(),
        mimetype,
        name,
        size,
        temp_file_path: path,
        upload_reference: None,
    }))
}

fn count(left: &mut u64) -> Result<()> {
    *left = left.checked_sub(1).ok_or_else(limit_error)?;
    Ok(())
}

fn limit_error() -> Error {
    too_large("Multipart limit has been reached")
}

fn too_large(message: &str) -> Error {
    Error::api(message, StatusCode::PAYLOAD_TOO_LARGE)
}

#[derive(Default)]
struct Field(Vec<String>);

impl Field {
    fn add(&mut self, value: String) {
        self.0.retain(|value| !value.is_empty());
        self.0.push(value);
    }

    fn text(mut self) -> Option<String> {
        let value = self.0.pop()?;
        (self.0.is_empty() && !value.is_empty()).then_some(value)
    }
}

enum Head {
    Empty,
    End,
    Part(HeaderMap, Bytes),
}

struct Reader {
    body: Body,
    buffer: BytesMut,
    boundary: Vec<u8>,
    size: u64,
    size_limit: u64,
}

impl Reader {
    async fn fill(&mut self) -> Result<bool> {
        let chunk = match &mut self.body {
            Body::Empty => None,
            Body::Bytes(bytes) => Some(mem::take(bytes)).filter(|bytes| !bytes.is_empty()),
            Body::Stream(stream) => poll_fn(|cx| stream.as_mut().poll_next(cx))
                .await
                .transpose()?,
        };
        let Some(chunk) = chunk else {
            return Ok(false);
        };
        self.size += chunk.len() as u64;
        if self.size > self.size_limit {
            return Err(too_large("Multipart request size limit has been reached"));
        }
        self.buffer.extend_from_slice(&chunk);
        Ok(true)
    }

    async fn piece(&mut self) -> Result<Option<Bytes>> {
        loop {
            let (length, is_boundary) = self.next_boundary();
            if length > 0 {
                return Ok(Some(self.buffer.split_to(length).freeze()));
            }
            if is_boundary {
                self.buffer.advance(self.boundary.len());
                return Ok(None);
            }
            if !self.fill().await? {
                return Err(Error::internal("Unexpected end of form"));
            }
        }
    }

    fn next_boundary(&self) -> (usize, bool) {
        let mut start = 0;
        while let Some(at) = self.buffer[start..].iter().position(|byte| *byte == b'\r') {
            start += at;
            let rest = &self.buffer[start..];
            if rest.starts_with(&self.boundary) {
                return (start, true);
            }
            if self.boundary.starts_with(rest) {
                return (start, false);
            }
            start += 1;
        }
        (self.buffer.len(), false)
    }

    async fn skip(&mut self) -> Result<()> {
        while self.piece().await?.is_some() {}
        Ok(())
    }

    async fn head(&mut self) -> Result<Head> {
        let malformed = || Error::internal("Malformed part header");
        let mut head = BytesMut::new();
        loop {
            if head.starts_with(b"--") {
                return Ok(Head::End);
            }
            if head.len() > 1 && !head.starts_with(b"\r\n") {
                self.skip().await?;
                return Ok(Head::Empty);
            }
            if let Some(end) = head.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                let first = head.split_off(end + 4).freeze();
                let headers = parse_head(&head[..end]).filter(|_| end + 2 <= HEAD_LIMIT);
                return Ok(Head::Part(headers.ok_or_else(malformed)?, first));
            }
            if head.len() > HEAD_LIMIT {
                return Err(malformed());
            }
            match self.piece().await? {
                Some(piece) => head.extend_from_slice(&piece),
                None if head.len() < 2 => return Ok(Head::Empty),
                None => return Err(malformed()),
            }
        }
    }
}

fn parse_head(head: &[u8]) -> Option<HeaderMap> {
    let mut lines: Vec<Vec<u8>> = Vec::new();
    let mut rest = head.strip_prefix(b"\r\n")?;
    while !rest.is_empty() {
        let end = rest.windows(2).position(|bytes| bytes == b"\r\n");
        let line = &rest[..end.unwrap_or(rest.len())];
        match lines.last_mut() {
            Some(folded) if line.starts_with(b" ") || line.starts_with(b"\t") => {
                folded.extend_from_slice(line);
            }
            _ => lines.push(line.to_vec()),
        }
        rest = end.map_or(&[], |end| &rest[end + 2..]);
    }
    let mut headers = HeaderMap::new();
    for line in lines {
        let colon = line.iter().position(|byte| *byte == b':')?;
        let name = HeaderName::from_bytes(&line[..colon]).ok()?;
        let mut value = Text(&line[colon + 1..]);
        value.skip_space();
        headers.append(name, HeaderValue::from_bytes(value.0).ok()?);
    }
    Some(headers)
}

struct Part {
    name: String,
    file_name: String,
    is_file: bool,
    mimetype: String,
    charset: String,
}

impl Part {
    fn new(head: &HeaderMap, preserve_path: bool) -> Option<Self> {
        let mut disposition = Text(head.get("content-disposition")?.as_bytes());
        let kind = disposition.take_while(is_token);
        if !kind.eq_ignore_ascii_case(b"form-data") {
            return None;
        }
        let mut params = disposition.params(true)?;
        let mut param = |name: &str| params.remove(name).filter(|value| !value.is_empty());
        let file_name = param("filename*").or_else(|| param("filename"));
        let file_name = file_name.map(|name| {
            if preserve_path {
                name
            } else {
                base_name(&name)
            }
        });
        let content_type = head
            .get("content-type")
            .and_then(|value| ContentType::parse(value.as_bytes()));
        let (mimetype, charset) = content_type.map_or(
            ("text/plain".into(), None),
            |ContentType {
                 essence,
                 mut params,
             }| (essence, params.remove("charset")),
        );
        Some(Self {
            name: param("name").unwrap_or_else(|| "undefined".into()),
            is_file: file_name.is_some() || mimetype == "application/octet-stream",
            file_name: file_name.unwrap_or_default(),
            mimetype,
            charset: charset.unwrap_or_else(|| "utf8".into()),
        })
    }
}

fn base_name(path: &str) -> String {
    match path.rsplit(['/', '\\']).next().unwrap_or_default() {
        "." | ".." => String::new(),
        name => name.into(),
    }
}

fn is_eligible(content_type: &str) -> bool {
    let allowed =
        |byte: u8| byte.is_ascii_alphanumeric() || b"_'\"()+,./:<=>?@[\\]^-".contains(&byte);
    let start = content_type.to_ascii_lowercase().find("multipart/");
    let Some(start) = start.filter(|_| content_type.contains("boundary=")) else {
        return false;
    };
    let mut segments = content_type[start + "multipart/".len()..].split(';');
    let subtype = segments.next().unwrap_or_default();
    !subtype.is_empty()
        && subtype.bytes().all(allowed)
        && segments.all(|segment| {
            segment
                .strip_prefix(' ')
                .unwrap_or(segment)
                .bytes()
                .all(allowed)
        })
}

struct ContentType {
    essence: String,
    params: BTreeMap<String, String>,
}

impl ContentType {
    fn parse(text: &[u8]) -> Option<Self> {
        let mut text = Text(text);
        let kind = text.take_while(is_token);
        if kind.is_empty() || text.next()? != b'/' {
            return None;
        }
        let subtype = text.take_while(is_token);
        if subtype.is_empty() {
            return None;
        }
        let essence =
            [kind, subtype].map(|part| String::from_utf8_lossy(part).to_ascii_lowercase());
        Some(Self {
            essence: essence.join("/"),
            params: text.params(false)?,
        })
    }
}

fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

struct Text<'a>(&'a [u8]);

impl<'a> Text<'a> {
    fn next(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn take_while(&mut self, allowed: impl Fn(u8) -> bool) -> &'a [u8] {
        let end = self.0.iter().position(|byte| !allowed(*byte));
        let (taken, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
        self.0 = rest;
        taken
    }

    fn skip_space(&mut self) {
        self.take_while(|byte| matches!(byte, b' ' | b'\t'));
    }

    fn params(mut self, is_disposition: bool) -> Option<BTreeMap<String, String>> {
        let mut params = BTreeMap::new();
        loop {
            self.skip_space();
            if self.0.is_empty() {
                return Some(params);
            }
            if self.next()? != b';' {
                return None;
            }
            self.skip_space();
            let name = String::from_utf8_lossy(self.take_while(is_token)).to_ascii_lowercase();
            if self.next()? != b'=' {
                return None;
            }
            let value = if is_disposition && name.ends_with('*') {
                self.extended()?
            } else {
                String::from_utf8_lossy(&self.plain()?).into_owned()
            };
            params.entry(name).or_insert(value);
        }
    }

    fn plain(&mut self) -> Option<Vec<u8>> {
        if *self.0.first()? != b'"' {
            let value = self.take_while(is_token);
            return (!value.is_empty()).then(|| value.to_vec());
        }
        self.next();
        let mut value = Vec::new();
        loop {
            match self.next()? {
                b'"' => return Some(value),
                b'\\' => {
                    let escaped = self.next()?;
                    if !matches!(escaped, b'"' | b'\\') {
                        value.push(b'\\');
                    }
                    value.push(escaped);
                }
                byte => value.push(byte),
            }
        }
    }

    fn extended(&mut self) -> Option<String> {
        let charset = self.take_while(|byte| is_token(byte) && !b"'*.|".contains(&byte));
        if self.next()? != b'\'' {
            return None;
        }
        self.take_while(|byte| byte != b'\'');
        self.next()?;
        self.0.first()?;
        let mut value = Vec::new();
        loop {
            value.extend_from_slice(
                self.take_while(|byte| is_token(byte) && !b"%'*".contains(&byte)),
            );
            if self.0.first() != Some(&b'%') {
                break;
            }
            let digit = |at: usize| char::from(*self.0.get(at)?).to_digit(16);
            value.push(u8::try_from(digit(1)? * 16 + digit(2)?).ok()?);
            self.0 = &self.0[3..];
        }
        decode(&value, std::str::from_utf8(charset).ok()?)
    }
}

fn decode(bytes: &[u8], charset: &str) -> Option<String> {
    match charset.to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => Some(String::from_utf8_lossy(bytes).into_owned()),
        "latin1" | "ascii" | "us-ascii" | "iso-8859-1" | "iso8859-1" | "iso88591"
        | "iso_8859-1" | "windows-1252" | "iso_8859-1:1987" | "cp1252" | "x-cp1252" => {
            Some(bytes.iter().copied().map(char::from).collect())
        }
        "utf16le" | "utf-16le" | "ucs2" | "ucs-2" => {
            let (units, _) = bytes.as_chunks();
            let units: Vec<u16> = units.iter().copied().map(u16::from_le_bytes).collect();
            Some(String::from_utf16_lossy(&units))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::{pin::Pin, task::Poll};

    use cargohold_contracts::{Settings, json};
    use futures_core::Stream;

    use super::*;

    struct Chunks(Bytes);

    impl Stream for Chunks {
        type Item = Result<Bytes>;

        fn poll_next(
            mut self: Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> Poll<Option<Self::Item>> {
            let next = !self.0.is_empty();
            Poll::Ready(next.then(|| Ok(self.0.split_to(1))))
        }
    }

    fn config(options: &Value) -> SanitizedConfig {
        SanitizedConfig {
            settings: Settings {
                body_parser: options.as_object().unwrap().clone(),
                ..Settings::default()
            },
            collections: Vec::new(),
            globals: Vec::new(),
            blocks: Vec::new(),
        }
    }

    fn run<T>(test: impl Future<Output = T>) -> T {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        runtime.unwrap().block_on(test)
    }

    fn describe(form: Result<Form>) -> Value {
        let form = match form {
            Ok(form) => form,
            Err(error) if error.is_public => {
                return json!({ "status": error.status.as_u16(), "message": error.message });
            }
            Err(error) => return json!({ "status": error.status.as_u16() }),
        };
        let describe = |file: &File| {
            let name = if file.name.starts_with("tmp-") {
                "tmp"
            } else {
                &file.name
            };
            let data: String = file.data.iter().copied().map(char::from).collect();
            json!({ "name": name, "mimetype": file.mimetype, "size": file.size, "data": data })
        };
        let files: Document = form
            .files
            .iter()
            .map(|(field, files)| (field.clone(), files.iter().map(describe).collect()))
            .collect();
        json!({ "payload": form.payload, "file": form.file, "files": files })
    }

    #[test]
    fn forms_match_payload() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../tests/multipart.json")).unwrap();
        for case in &cases {
            let text = |name: &str| case[name].as_str().unwrap();
            let config = config(&case["options"]);
            let body = text("body").chars().map(|char| char as u8);
            let body: Bytes = body.collect::<Vec<_>>().into();
            let slow = Body::Stream(Box::pin(Chunks(body.clone())));
            for body in [Body::Bytes(body), slow] {
                let form = run(read_form(&config, text("type"), body));
                assert_eq!(describe(form), case["result"], "{}", text("name"));
            }
        }
    }

    #[test]
    fn temp_files_are_removed_after_an_error() {
        let directory = std::env::temp_dir().join(temp_name());
        let config = config(&json!({ "useTempFiles": true, "tempFileDir": directory }));
        let part =
            "--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\n\r\nabc\r\n";
        let count = || std::fs::read_dir(&directory).unwrap().count();
        let read = |body: String| {
            run(read_form(
                &config,
                "multipart/form-data; boundary=b",
                body.into(),
            ))
        };

        assert!(read(part.repeat(2)).is_err());
        assert_eq!(count(), 0);
        let form = read(format!("{part}--b--")).unwrap();
        let file = &form.files["file"][0];
        let path = file.temp_file_path.as_ref().unwrap();
        assert_eq!((file.size, file.data.len()), (3, 0));
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
        assert_eq!(count(), 1);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
