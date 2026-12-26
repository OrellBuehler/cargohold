use std::{
    mem,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, ready},
};

use bytes::Bytes;
use cargohold_contracts::{
    Body, Count, Document, Error, File, Find, Locale, Req, Response, Result, SanitizedCollection,
    Select, Sort, User, Value, Where, document, field, json_response,
};
use cargohold_js::{Js, Prop, log, read_json, stringify};
use cargohold_local_api::LocalApi;
use futures_core::Stream;
use http::{HeaderValue, StatusCode, header};
use indexmap::IndexSet;

use super::{
    DEFAULT_BATCH_SIZE, ExportBatchArgs, ExportOptions, Format, ImportExportOptions, Limit,
    PreviewRequest,
    columns::{PathPattern, SchemaColumns, merge},
    csv,
    exports::{file_name, limit_error},
    fields::{CUSTOM, FieldTransforms, Transforms, export_transforms, object_at, without_disabled},
    flatten::flatten,
    submitted_values,
};

pub(super) struct ExportRequest {
    pub batch_size: i64,
    pub max_limit: Option<i64>,
    pub collection: String,
    pub doc: Arc<Document>,
    pub draft: bool,
    pub fields: Vec<String>,
    pub filter: Where,
    pub format: Format,
    pub limit: Option<f64>,
    pub locale: Option<Locale>,
    pub name: Option<String>,
    pub page: i64,
    pub sort: Option<Sort>,
}

fn number(value: Option<&Value>) -> Option<f64> {
    value?.as_f64()
}

fn is_yes(value: Option<&Value>) -> bool {
    value.is("yes")
}

fn field_paths(value: Option<&Value>) -> Result<Vec<String>> {
    let paths: Vec<_> = value
        .list()
        .into_iter()
        .flatten()
        .map(Js::to_text)
        .collect();
    let is_reserved = |name| matches!(name, "__proto__" | "constructor" | "prototype");
    if paths
        .iter()
        .any(|path| str::split(path, '.').any(is_reserved))
    {
        return Err(Error::api("Invalid field path.", StatusCode::BAD_REQUEST).public(true));
    }
    Ok(paths)
}

fn read_as<T: serde::de::DeserializeOwned>(value: Option<&Value>) -> Result<Option<T>> {
    let value = value.filter(|value| !value.is_null());
    Ok(value.cloned().map(serde_json::from_value).transpose()?)
}

impl ExportRequest {
    pub(super) fn read(data: &Document, doc: Document) -> Result<Self> {
        Ok(Self {
            batch_size: number(data.prop("batchSize"))
                .map_or(DEFAULT_BATCH_SIZE, |size| size as i64),
            collection: data.prop("collectionSlug").to_text(),
            doc: Arc::new(doc),
            draft: is_yes(data.prop("drafts")),
            fields: field_paths(data.prop("fields"))?,
            filter: read_as(data.prop("where"))?.unwrap_or_default(),
            format: Format::read(data.prop("format")).unwrap_or(Format::Csv),
            limit: number(data.prop("limit")),
            locale: locale(data.prop("locale")),
            max_limit: number(data.prop("maxLimit")).map(|limit| limit as i64),
            name: data.prop("name").and_then(Value::as_str).map(Into::into),
            page: number(data.prop("page"))
                .map_or(1, |page| page as i64)
                .max(1),
            sort: read_as(data.prop("sort"))?,
        })
    }

    fn max_docs(&self) -> Option<i64> {
        let limits = [self.limit.map(|limit| limit as i64), self.max_limit];
        limits
            .into_iter()
            .flatten()
            .filter(|limit| *limit > 0)
            .min()
    }
}

fn locale(value: Option<&Value>) -> Option<Locale> {
    value?.as_str().map(Locale::from)
}

fn only_published(filter: Where, draft: bool, collection: &SanitizedCollection) -> Where {
    match draft || !collection.versions.is_enabled() {
        true => filter,
        false => Where::all_of([filter, field("_status").equals("published")]),
    }
}

fn locales_of(locale: Option<&Locale>, req: &Req) -> Vec<String> {
    let localization = req.cms.config.localization.as_ref();
    let localization = localization.filter(|_| locale == Some(&Locale::All));
    let locales = localization
        .into_iter()
        .flat_map(|localization| &localization.locales);
    locales.map(|locale| locale.code.clone()).collect()
}

pub(super) fn disabled_fields(collection: &SanitizedCollection) -> Vec<String> {
    let custom = collection.admin.custom.get(CUSTOM);
    let paths = custom.prop("disabledFields").and_then(Value::as_array);
    paths.into_iter().flatten().map(Js::to_text).collect()
}

struct Converter {
    collection: Arc<SanitizedCollection>,
    disabled: Vec<String>,
    doc: Arc<Document>,
    fields: Vec<String>,
    format: Format,
    locales: Vec<String>,
    options: ExportOptions,
    req: Req,
    total_batches: i64,
    transforms: Transforms,
}

struct Batch {
    docs: Arc<Vec<Document>>,
    number: i64,
    rows: Vec<Document>,
}

impl Converter {
    fn row(&self, doc: &Document) -> Document {
        match self.format {
            Format::Csv => {
                let mut row = flatten(doc, &self.fields, &self.transforms);
                let patterns = self.disabled.iter();
                let patterns: Vec<_> = patterns
                    .map(|path| PathPattern::of_disabled_field(path))
                    .collect();
                row.retain(|name, _| !patterns.iter().any(|pattern| pattern.matches(name)));
                row
            }
            Format::Json => {
                let transforms = FieldTransforms {
                    config: &self.req.cms.config,
                    format: self.format,
                    hook: "beforeExport",
                    transforms: &self.transforms,
                };
                let row = transforms.apply(doc.clone(), &self.collection.flattened_fields);
                without_disabled(row, &self.disabled)
            }
        }
    }

    async fn convert(&self, number: i64, docs: Vec<Document>) -> Result<Batch> {
        let rows = docs.iter().map(|doc| self.row(doc)).collect();
        let mut batch = Batch {
            docs: Arc::new(docs),
            number,
            rows,
        };
        self.change(&mut batch).await?;
        Ok(batch)
    }

    async fn change(&self, batch: &mut Batch) -> Result<()> {
        if let Some(before) = &self.options.before
            && !batch.rows.is_empty()
        {
            let rows = mem::take(&mut batch.rows);
            batch.rows = before.call(self.hook_args(batch, rows)).await?;
        }
        Ok(())
    }

    async fn finish(&self, batch: Batch) -> Result<Vec<Document>> {
        if let Some(after) = &self.options.after
            && !batch.rows.is_empty()
        {
            after
                .call(self.hook_args(&batch, batch.rows.clone()))
                .await?;
        }
        Ok(batch.rows)
    }

    fn hook_args(&self, batch: &Batch, data: Vec<Document>) -> ExportBatchArgs {
        ExportBatchArgs {
            batch_number: batch.number,
            data,
            export_doc: self.doc.clone(),
            format: self.format,
            original_data: batch.docs.clone(),
            req: self.req.clone(),
            total_batches: self.total_batches,
        }
    }

    fn columns(&self, rows: &[Document]) -> Vec<String> {
        let schema = SchemaColumns {
            disabled: &self.disabled,
            fields: &self.collection.flattened_fields,
            locales: &self.locales,
            selected: &self.fields,
        };
        let names: IndexSet<_> = rows.iter().flat_map(Document::keys).cloned().collect();
        let mut columns = merge(schema.names(), &names);
        if self.options.before.is_some() && !rows.is_empty() {
            columns.retain(|column| names.contains(column));
        }
        columns
    }
}

struct Export {
    batch_size: i64,
    converter: Converter,
    fetched: i64,
    find: Find,
    is_done: bool,
    max_docs: Option<i64>,
    name: String,
    number: i64,
    page: i64,
}

impl Export {
    async fn start(
        request: ExportRequest,
        user: Option<User>,
        req: &Req,
        options: &ImportExportOptions,
    ) -> Result<Self> {
        let slug = request.collection.as_str();
        let collection = req.cms.config.collection(slug).cloned();
        let collection = collection
            .ok_or_else(|| Error::internal(format!("Collection with slug {slug} not found.")))?;
        let user = user.or_else(|| req.user.clone());
        let user = user
            .ok_or_else(|| Error::internal("User authentication is required to create exports."))?;
        let max_docs = request.max_docs();
        let batch_size = request.batch_size.max(1);
        let locale = request.locale.or_else(|| req.locale.clone());

        let count = Count::new(slug).user(user.clone());
        let total = match req.cms.count(count).await {
            Ok(total) => Some(total.total_docs),
            Err(error) if error.status == StatusCode::FORBIDDEN => None,
            Err(error) => return Err(error),
        };
        let total_docs = total.unwrap_or(0);
        let batches = |docs: i64| (docs + batch_size - 1) / batch_size;
        let docs = max_docs.map_or(total_docs, |max| max.min(total_docs));

        let mut find = Find::new(slug)
            .depth(1)
            .draft(request.draft)
            .filter(only_published(request.filter, request.draft, &collection))
            .user(user);
        find.request.locale = locale.clone();
        find.sort = request.sort;
        if !request.fields.is_empty() {
            find.select = Some(Select::include(request.fields.iter().map(String::as_str)));
        }
        let extension = request.format.as_str();
        let name = request.name.unwrap_or_else(file_name);
        let is_page_known = request.page <= batches(total_docs).max(1);
        Ok(Self {
            batch_size,
            fetched: 0,
            find,
            is_done: total.is_none(),
            max_docs,
            name: format!("{name}-{slug}.{extension}"),
            number: 0,
            page: if is_page_known { request.page } else { 1 },
            converter: Converter {
                disabled: disabled_fields(&collection),
                doc: request.doc,
                fields: request.fields,
                format: request.format,
                locales: locales_of(locale.as_ref(), req),
                options: options.export_of(slug),
                req: req.clone(),
                total_batches: batches(docs).max(1),
                transforms: export_transforms(&collection.flattened_fields),
                collection,
            },
        })
    }

    async fn next(&mut self) -> Result<Option<Batch>> {
        if self.is_done {
            return Ok(None);
        }
        let rest = self.max_docs.map(|max| max - self.fetched);
        let is_first = self.number == 0;
        let limit = rest
            .filter(|_| is_first)
            .map_or(self.batch_size, |rest| rest.min(self.batch_size));
        let find = self.find.clone().limit(limit).page(self.page);
        let page = self.converter.req.cms.find(find).await?;
        let mut docs = page.docs;
        if let Some(rest) = rest {
            docs.truncate(usize::try_from(rest).unwrap_or(0));
        }
        self.fetched += docs.len() as i64;
        self.number += 1;
        self.page += 1;
        let is_full = self.max_docs.is_some_and(|max| self.fetched >= max);
        self.is_done = is_full || !page.info.has_next_page;
        if docs.is_empty() {
            self.is_done = true;
            return Ok(None);
        }
        self.converter.convert(self.number, docs).await.map(Some)
    }

    fn mimetype(&self) -> &'static str {
        match self.converter.format {
            Format::Csv => "text/csv; charset=utf-8",
            Format::Json => "application/json",
        }
    }
}

pub(super) async fn run(
    request: ExportRequest,
    user: Option<User>,
    req: &Req,
    options: &ImportExportOptions,
) -> Result<File> {
    if options.debug {
        log::debug(format!(
            "[createExport] Starting export of {}",
            request.collection
        ));
    }
    let mut export = Export::start(request, user, req, options).await?;
    let mut rows = Vec::new();
    while let Some(batch) = export.next().await? {
        rows.extend(export.converter.finish(batch).await?);
    }
    let mut content = match export.converter.format {
        Format::Csv => csv::write(&export.converter.columns(&rows), &rows, true),
        Format::Json => {
            let rows: Vec<_> = rows.iter().map(stringify).collect();
            format!("[{}]", rows.join(",\n"))
        }
    };
    if content.is_empty() {
        content.push('\n');
    }
    if options.debug {
        log::debug(format!("[createExport] Exported {} documents", rows.len()));
    }
    Ok(File {
        mimetype: export.mimetype().into(),
        size: content.len() as u64,
        data: content.into(),
        name: export.name,
        ..File::default()
    })
}

struct Download {
    columns: Option<Vec<String>>,
    export: Export,
    has_rows: bool,
    is_closed: bool,
}

impl Download {
    async fn next(&mut self) -> Result<Option<Bytes>> {
        if self.is_closed {
            return Ok(None);
        }
        let batch = self.export.next().await?;
        self.is_closed = self.export.is_done;
        let mut text = String::new();
        let converter = &self.export.converter;
        let rows = batch.as_ref().map_or(&[][..], |batch| &batch.rows);
        match converter.format {
            Format::Csv if batch.is_none() => {}
            Format::Csv => {
                let is_first = self.columns.is_none();
                let columns = self.columns.get_or_insert_with(|| converter.columns(rows));
                text = csv::write(columns, rows, is_first);
            }
            Format::Json => {
                for row in rows {
                    text.push(if self.has_rows { ',' } else { '[' });
                    text.push_str(&stringify(row));
                    self.has_rows = true;
                }
                if self.is_closed {
                    text.push_str(if self.has_rows { "]" } else { "[]" });
                }
            }
        }
        if let Some(batch) = batch {
            converter.finish(batch).await?;
        }
        Ok(Some(text.into()))
    }
}

type NextChunk = Pin<Box<dyn Future<Output = (Result<Option<Bytes>>, Download)> + Send>>;

struct Chunks(Option<NextChunk>);

impl Chunks {
    fn new(download: Download) -> Self {
        Self(Some(next_chunk(download)))
    }
}

fn next_chunk(mut download: Download) -> NextChunk {
    Box::pin(async move { (download.next().await, download) })
}

impl Stream for Chunks {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let Some(next) = &mut self.0 else {
            return Poll::Ready(None);
        };
        let (chunk, download) = ready!(next.as_mut().poll(context));
        self.0 = matches!(chunk, Ok(Some(_))).then(|| next_chunk(download));
        Poll::Ready(chunk.transpose())
    }
}

pub(super) async fn download(req: Req, options: Arc<ImportExportOptions>) -> Result<Response> {
    answer_download(&req, &options).await.or_else(|error| {
        let message = error.to_string();
        let message = match message.as_str() {
            "" => "Something went wrong",
            message => message,
        };
        let answer = document! { "errors": [{ "message": message }] };
        json_response(StatusCode::BAD_REQUEST, &answer)
    })
}

async fn answer_download(req: &Req, options: &ImportExportOptions) -> Result<Response> {
    let body = read_json(req).await?;
    let data = body.prop("data").and_then(Value::as_object);
    let data = data.ok_or_else(|| Error::internal("Request data is required."))?;
    let slug = data.prop("collectionSlug").to_text();
    log::info(format!("Download request received {slug}"));

    let target = options.export_of(&slug);
    let format = data.prop("format").filter(|format| format.is_truthy());
    if let (Some(own), Some(format)) = (target.format, format.map(Js::to_text))
        && format != own.as_str()
    {
        let own = own.as_str();
        return Err(Error::internal(format!(
            "Export format '{format}' is not supported for collection '{slug}'. Only '{own}' format is allowed.",
        )));
    }
    let request = ExportRequest {
        max_limit: Limit::resolve(target.limit.as_ref(), req).await?,
        ..ExportRequest::read(data, submitted_values(data))?
    };
    if let Some(message) = limit_error(request.limit, req) {
        return Err(Error::internal(message));
    }
    let export = Export::start(request, None, req, options).await?;
    let name = format!("attachment; filename=\"{}\"", export.name);
    let name = HeaderValue::from_bytes(name.as_bytes())
        .map_err(|_| Error::internal("The name of the file is not valid."))?;
    let mimetype = HeaderValue::from_static(export.mimetype());
    let chunks = Chunks::new(Download {
        columns: None,
        export,
        has_rows: false,
        is_closed: false,
    });
    let mut response = Response::new(Body::Stream(Box::pin(chunks)));
    response
        .headers_mut()
        .insert(header::CONTENT_DISPOSITION, name);
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, mimetype);
    Ok(response)
}

pub(super) async fn preview(req: Req, options: Arc<ImportExportOptions>) -> Result<Response> {
    let preview = PreviewRequest::read(&req).await?;
    let data = &preview.data;
    let slug = preview.collection();
    let Some(collection) = req.cms.config.collection(&slug).cloned() else {
        let error = format!("Collection with slug {slug} not found");
        return json_response(StatusCode::BAD_REQUEST, &document! { "error": error });
    };
    let target = options.export_of(&slug);
    let max_limit = Limit::resolve(target.limit.as_ref(), &req).await?;
    let fields = field_paths(data.prop("fields"))?;
    let draft = is_yes(data.prop("draft"));
    let filter = read_as(data.prop("where"))?.unwrap_or_default();
    let filter = only_published(filter, draft, &collection);

    let count = Count::new(slug.as_str()).filter(filter.clone()).req(&req);
    let mut total = req.cms.count(count).await?.total_docs;
    let limits = [
        number(data.prop("limit")).map(|limit| limit as i64),
        max_limit,
    ];
    for limit in limits.into_iter().flatten().filter(|limit| *limit > 0) {
        total = total.min(limit);
    }

    let locale = locale(data.prop("locale"));
    let converter = Converter {
        disabled: disabled_fields(&collection),
        doc: preview.form.clone(),
        fields,
        format: Format::read(data.prop("format")).unwrap_or(Format::Json),
        locales: locales_of(locale.as_ref(), &req),
        options: target,
        total_batches: 1,
        transforms: export_transforms(&collection.flattened_fields),
        req: req.clone(),
        collection,
    };
    let start = preview.start();
    let mut rows = Vec::new();
    if start < total {
        let mut find = Find::new(slug)
            .depth(1)
            .draft(draft)
            .filter(filter)
            .limit(preview.limit)
            .page(preview.page)
            .req(&req);
        if locale.is_some() {
            find.request.locale = locale;
        }
        find.sort = read_as(data.prop("sort"))?;
        if !converter.fields.is_empty() {
            find.select = Some(Select::include(converter.fields.iter().map(String::as_str)));
        }
        let mut docs = req.cms.find(find).await?.docs;
        docs.truncate(usize::try_from(total - start).unwrap_or(0));
        rows = converter.preview(docs).await?;
    }

    let mut answer = preview.answer(total, max_limit);
    answer.insert("exportTotalDocs".into(), total.into());
    if converter.format == Format::Csv {
        let columns = converter.columns(&rows);
        if converter.fields.is_empty() {
            for row in &mut rows {
                for column in &columns {
                    row.entry(column.as_str()).or_insert(Value::Null);
                }
            }
        }
        answer.insert("columns".into(), columns.into_iter().collect());
    }
    answer.insert("docs".into(), rows.into_iter().map(Value::Object).collect());
    json_response(StatusCode::OK, &answer)
}

impl Converter {
    async fn preview(&self, docs: Vec<Document>) -> Result<Vec<Document>> {
        let rows = docs.iter().map(|doc| {
            let row = self.row(doc);
            match self.format == Format::Json && !self.fields.is_empty() {
                true => pick(&row, &self.fields),
                false => row,
            }
        });
        let rows = rows.collect();
        let mut batch = Batch {
            docs: Arc::new(docs),
            number: 1,
            rows,
        };
        self.change(&mut batch).await?;
        Ok(batch.rows)
    }
}

fn pick(row: &Document, paths: &[String]) -> Document {
    let mut picked = Document::new();
    for path in paths {
        pick_path(row, &mut picked, path);
    }
    picked
}

fn pick_path(row: &Document, picked: &mut Document, path: &str) {
    let Some((name, rest)) = path.split_once('.') else {
        picked.insert(path.into(), row.get(path).cloned().unwrap_or_default());
        return;
    };
    let Some(Value::Array(rows)) = row.get(name) else {
        let empty = Document::new();
        let child = row.get(name).and_then(Value::as_object).unwrap_or(&empty);
        return pick_path(child, object_at(picked, name), rest);
    };
    let list = picked.entry(name).or_insert(Value::Null);
    if !list.is_array() {
        *list = rows
            .iter()
            .map(|_| Value::Object(Document::new()))
            .collect();
    }
    let picked = list.as_array_mut().into_iter().flatten();
    for (row, picked) in rows.iter().zip(picked) {
        if let (Value::Object(row), Value::Object(picked)) = (row, picked) {
            pick_path(row, picked, rest);
        }
    }
}
