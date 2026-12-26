use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD};
use cargohold_contracts::{
    Create, Document, Error, Find, Id, Locale, Req, Response, Result, SanitizedCollection,
    UpdateById, User, Value, document, field, json, json_response,
};
use cargohold_js::{Js, Prop, log};
use cargohold_local_api::LocalApi;
use http::StatusCode;
use indexmap::IndexMap;
use serde::Serialize;

use super::{
    Format, ImportBatchArgs, ImportExportOptions, ImportedBatchArgs, Limit, PreviewRequest,
    VersionStatus, csv,
    export::disabled_fields,
    fields::{FieldTransforms, import_transforms, without_disabled},
    imports::UploadedFile,
    unflatten::unflatten,
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ImportIssue {
    pub doc: Document,
    pub error: String,
    pub index: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ImportResult {
    pub errors: Vec<ImportIssue>,
    pub imported: usize,
    pub total: usize,
    pub updated: usize,
}

impl ImportResult {
    fn status(&self) -> &'static str {
        match (self.errors.len(), self.imported + self.updated) {
            (0, _) => "completed",
            (_, 0) => "failed",
            _ => "partial",
        }
    }

    pub(super) fn to_changes(&self) -> Document {
        let mut summary = document! {
            "imported": self.imported,
            "issues": self.errors.len(),
            "total": self.total,
            "updated": self.updated,
        };
        if !self.errors.is_empty() {
            let issues = self.errors.iter();
            let issues = issues.map(
                |issue| json!({ "data": issue.doc, "error": issue.error, "row": issue.index + 1 }),
            );
            summary.insert("issueDetails".into(), issues.collect());
        }
        document! { "status": self.status(), "summary": summary }
    }

    pub(super) fn failure(error: &Error) -> Document {
        document! {
            "status": "failed",
            "summary": {
                "imported": 0,
                "issueDetails": [{ "data": {}, "error": error.to_string(), "row": 0 }],
                "issues": 1,
                "total": 0,
                "updated": 0,
            },
        }
    }
}

#[derive(Default)]
pub(super) struct ImportRequest {
    pub batch_size: i64,
    pub file: UploadedFile,
    pub max_limit: Option<i64>,
    pub status: VersionStatus,
    pub user: Option<User>,
    pub collection: String,
    pub doc: Arc<Document>,
    pub match_field: String,
    pub mode: String,
}

impl ImportRequest {
    pub(super) fn read(doc: &Document) -> Self {
        let text = |name: &str, default: &str| match doc.prop(name) {
            Some(Value::String(text)) if !text.is_empty() => text.clone(),
            _ => default.into(),
        };
        Self {
            collection: text("collectionSlug", ""),
            doc: Arc::new(doc.clone()),
            match_field: text("matchField", "id"),
            mode: text("importMode", "create"),
            ..Self::default()
        }
    }
}

fn refused(message: impl Into<String>, status: StatusCode) -> Error {
    Error::api(message, status).public(true)
}

struct Parsed {
    docs: Vec<Document>,
    original: Vec<Document>,
}

fn parse(
    data: &[u8],
    format: Format,
    collection: &SanitizedCollection,
    req: &Req,
) -> Result<Parsed> {
    let fields = &collection.flattened_fields;
    let transforms = import_transforms(fields);
    if format == Format::Csv {
        let table = csv::parse(data)?;
        return Ok(Parsed {
            docs: unflatten(&table, fields, &transforms),
            original: table.rows,
        });
    }
    let original = parse_json(data)?;
    let transforms = FieldTransforms {
        config: &req.cms.config,
        format,
        hook: "beforeImport",
        transforms: &transforms,
    };
    Ok(Parsed {
        docs: original
            .iter()
            .map(|doc| transforms.apply(doc.clone(), fields))
            .collect(),
        original,
    })
}

fn parse_json(data: &[u8]) -> Result<Vec<Document>> {
    let invalid = |error| {
        log::error(format!("Error parsing JSON: {error}"));
        Error::internal("Invalid JSON format")
    };
    let docs: Value = serde_json::from_slice(data).map_err(invalid)?;
    if !docs.is_array() {
        return Err(Error::internal(
            "JSON import data must be an array of documents",
        ));
    }
    serde_json::from_value(docs).map_err(invalid)
}

pub(super) async fn run(
    request: ImportRequest,
    req: &Req,
    options: &ImportExportOptions,
) -> Result<ImportResult> {
    let user = request.user.ok_or_else(|| {
        refused(
            "User is required for import operations",
            StatusCode::UNAUTHORIZED,
        )
    })?;
    let slug = request.collection;
    if slug.is_empty() {
        return Err(refused(
            "Collection slug is required",
            StatusCode::BAD_REQUEST,
        ));
    }
    let collection = req.cms.config.collection(&slug).cloned().ok_or_else(|| {
        let message = format!("Collection with slug {slug} not found");
        refused(message, StatusCode::BAD_REQUEST)
    })?;
    let hooks = options.import_of(&slug);
    let UploadedFile { data, format } = request.file;
    let Parsed { docs, original } = parse(&data, format, &collection, req)?;
    let count = docs.len();
    if options.debug {
        log::debug(format!("Importing {count} documents into {slug}"));
    }
    let max_limit = request.max_limit.filter(|limit| *limit > 0);
    if let Some(limit) = max_limit
        && usize::try_from(limit).is_ok_and(|limit| count > limit)
    {
        let message = format!("Import file contains {count} documents but limit is {limit}");
        return Err(refused(message, StatusCode::BAD_REQUEST));
    }
    let disabled = disabled_fields(&collection);
    let docs: Vec<_> = docs
        .into_iter()
        .map(|doc| without_disabled(doc, &disabled))
        .collect();

    let importer = Importer {
        collection,
        match_field: request.match_field,
        mode: request.mode,
        req: req.with(|parts| {
            parts.transaction = None;
            parts.data_loader = (parts.cms.operations.data_loader)();
        }),
        status: request.status,
        user,
    };
    let batch_size = usize::try_from(request.batch_size).unwrap_or(1).max(1);
    let total_batches = count.div_ceil(batch_size).max(1) as i64;
    let mut original = original.chunks(batch_size);
    let mut result = ImportResult {
        total: count,
        ..ImportResult::default()
    };
    let mut docs = docs.into_iter().peekable();
    let mut batch_number = 0;
    while docs.peek().is_some() {
        batch_number += 1;
        let mut batch: Vec<_> = docs.by_ref().take(batch_size).collect();
        let original_data = original.next().unwrap_or_default().to_vec();
        let original_data = Arc::new(original_data);
        if let Some(before) = &hooks.before {
            let args = ImportBatchArgs {
                batch_number,
                data: batch,
                format,
                import_doc: request.doc.clone(),
                original_data: original_data.clone(),
                req: req.clone(),
                total_batches,
            };
            batch = before.call(args).await?;
        }
        let first_index = (batch_number as usize - 1) * batch_size;
        let own = importer.save_all(batch, first_index).await;
        result.imported += own.imported;
        result.updated += own.updated;
        result.errors.extend(own.errors.iter().cloned());
        if let Some(after) = &hooks.after {
            let args = ImportedBatchArgs {
                batch_number,
                format,
                import_doc: request.doc.clone(),
                original_data,
                req: req.clone(),
                result: own,
                total_batches,
            };
            after.call(args).await?;
        }
    }
    if options.debug {
        let ImportResult {
            errors,
            imported,
            updated,
            ..
        } = &result;
        let errors = errors.len();
        log::debug(format!(
            "Imported {imported}, updated {updated}, {errors} errors"
        ));
    }
    Ok(result)
}

struct Importer {
    collection: Arc<SanitizedCollection>,
    match_field: String,
    mode: String,
    req: Req,
    status: VersionStatus,
    user: User,
}

enum Saved {
    Created,
    Updated,
}

struct Localized {
    data: Document,
    locale: Option<Locale>,
    others: IndexMap<String, Document>,
}

impl Importer {
    async fn save_all(&self, docs: Vec<Document>, first_index: usize) -> ImportResult {
        let mut result = ImportResult {
            total: docs.len(),
            ..ImportResult::default()
        };
        for (index, doc) in docs.into_iter().enumerate() {
            match self.save(&doc).await {
                Ok(Saved::Created) => result.imported += 1,
                Ok(Saved::Updated) => result.updated += 1,
                Err(error) => result.errors.push(ImportIssue {
                    doc,
                    error: error.to_string(),
                    index: first_index + index,
                }),
            }
        }
        result
    }

    async fn save(&self, doc: &Document) -> Result<Saved> {
        let has_upsert = match self.mode.as_str() {
            "create" => return self.create(doc.clone()).await,
            "update" => false,
            "upsert" => true,
            mode => return Err(Error::internal(format!("Unknown import mode: {mode}"))),
        };
        let name = &self.match_field;
        let value = doc.get(name).filter(|value| value.is_truthy());
        let value = value.ok_or_else(|| {
            Error::internal(format!("Match field \"{name}\" not found in document"))
        })?;
        let text = value.as_str().map_or_else(|| value.to_string(), Into::into);
        let find = Find::new(self.collection.slug.as_str())
            .depth(0)
            .filter(field(name).equals(value.clone()))
            .req(&self.req)
            .user(self.user.clone());
        let found = match self.req.cms.find_one(find).await {
            Err(_) if name == "id" && !is_object_id(&text) => {
                if !has_upsert {
                    let message = format!("Invalid ID format for update: {text}");
                    return Err(Error::internal(message));
                }
                None
            }
            found => found?,
        };
        match found {
            Some(found) => self.update(found.prop("id").to_id(), doc.clone()).await,
            None if has_upsert => self.create(doc.clone()).await,
            None => {
                let message = format!("Document with {name}=\"{text}\" not found");
                Err(Error::internal(message))
            }
        }
    }

    async fn create(&self, mut doc: Document) -> Result<Saved> {
        if self.collection.custom_id_type.is_none() {
            doc.shift_remove("id");
        }
        let has_versions = self.collection.versions.is_enabled();
        let mut is_draft = false;
        if has_versions {
            let status = doc
                .get("_status")
                .filter(|status| status.is_truthy())
                .cloned();
            let status = status.unwrap_or_else(|| self.status.as_str().into());
            is_draft = status == "draft";
            doc.insert("_status".into(), status);
        }
        let Localized {
            data,
            locale,
            others,
        } = self.localized(doc);
        let mut create = Create::new(self.collection.slug.as_str(), data)
            .draft(is_draft)
            .req(&self.req)
            .user(self.user.clone());
        if let Some(locale) = locale {
            create = create.locale(locale);
        }
        let saved = self.req.cms.create(create).await?;
        self.update_others(&saved.prop("id").to_id(), others).await;
        Ok(Saved::Created)
    }

    async fn update(&self, id: Id, mut doc: Document) -> Result<Saved> {
        for name in ["id", "_id", "createdAt", "updatedAt"] {
            doc.shift_remove(name);
        }
        let Localized {
            data,
            locale,
            others,
        } = self.localized(doc);
        self.update_in(&id, data, locale).await?;
        self.update_others(&id, others).await;
        Ok(Saved::Updated)
    }

    async fn update_in(&self, id: &Id, data: Document, locale: Option<Locale>) -> Result<()> {
        let mut update = UpdateById::new(self.collection.slug.as_str(), id.clone(), data)
            .depth(0)
            .req(&self.req)
            .user(self.user.clone());
        if let Some(locale) = locale {
            update = update.locale(locale);
        }
        self.req.cms.update_by_id(update).await?;
        Ok(())
    }

    async fn update_others(&self, id: &Id, others: IndexMap<String, Document>) {
        for (locale, data) in others {
            let result = self
                .update_in(id, data, Some(Locale::Code(locale.clone())))
                .await;
            if let Err(error) = result {
                let message =
                    format!("Failed to update locale {locale} for document {id}: {error}");
                log::error(message);
            }
        }
    }

    fn localized(&self, doc: Document) -> Localized {
        let mut localized = Localized {
            data: Document::new(),
            locale: None,
            others: IndexMap::new(),
        };
        let localization = self.req.cms.config.localization.as_ref();
        let Some(localization) = localization else {
            localized.data = doc;
            return localized;
        };
        for (name, value) in doc {
            let by_locale = value.as_object().into_iter().flatten();
            let mut by_locale: IndexMap<_, _> = by_locale
                .filter(|(code, _)| localization.locale(code).is_some())
                .map(|(code, value)| (code.clone(), value.clone()))
                .collect();
            let own = by_locale.shift_remove(&localization.default_locale);
            let own = own.or_else(|| by_locale.shift_remove_index(0).map(|(_, value)| value));
            let is_localized = own.is_some();
            localized.data.insert(name.clone(), own.unwrap_or(value));
            if is_localized {
                localized.locale = Some(Locale::Code(localization.default_locale.clone()));
            }
            for (code, value) in by_locale {
                localized
                    .others
                    .entry(code)
                    .or_default()
                    .insert(name.clone(), value);
            }
        }
        localized
    }
}

fn is_object_id(text: &str) -> bool {
    text.len() == 24 && text.bytes().all(|digit| digit.is_ascii_hexdigit())
}

pub(super) async fn preview(req: Req, options: Arc<ImportExportOptions>) -> Result<Response> {
    let preview = PreviewRequest::read(&req).await?;
    let slug = preview.collection();
    let refuse =
        |error: String| json_response(StatusCode::BAD_REQUEST, &document! { "error": error });
    let Some(collection) = req.cms.config.collection(&slug) else {
        return refuse(format!("Collection with slug {slug} not found"));
    };
    let hooks = options.import_of(&slug);
    let max_limit = Limit::resolve(hooks.limit.as_ref(), &req).await?;
    let file = preview.data.prop("fileData").and_then(Value::as_str);
    let Some(file) = file.filter(|file| !file.is_empty()) else {
        return refuse("No file data provided".into());
    };
    let docs = async {
        let format = Format::read(preview.data.prop("format")).unwrap_or(Format::Json);
        let data = STANDARD_NO_PAD.decode(file.trim_end_matches('='));
        let data = data.map_err(|error| Error::internal(error.to_string()))?;
        let Parsed { mut docs, original } = parse(&data, format, collection, &req)?;
        if let Some(before) = hooks.before.filter(|_| !docs.is_empty()) {
            let args = ImportBatchArgs {
                batch_number: 1,
                data: docs,
                format,
                import_doc: preview.form.clone(),
                original_data: Arc::new(original),
                req: req.clone(),
                total_batches: 1,
            };
            docs = before.call(args).await?;
        }
        Ok(docs)
    };
    let docs: Result<_> = docs.await;
    let docs = match docs {
        Ok(docs) => docs,
        Err(error) => {
            log::error(format!("Error parsing import preview data: {error}"));
            let error = document! { "error": "Failed to parse file data" };
            return json_response(StatusCode::INTERNAL_SERVER_ERROR, &error);
        }
    };
    let disabled = disabled_fields(collection);
    let total = docs.len() as i64;
    let start = usize::try_from(preview.start()).unwrap_or(usize::MAX);
    let shown = docs.into_iter().skip(start).take(preview.limit as usize);
    let shown = shown.map(|doc| Value::Object(without_disabled(doc, &disabled)));

    let mut answer = preview.answer(total, max_limit);
    let is_exceeded = max_limit.is_some_and(|limit| limit > 0 && total > limit);
    answer.insert("docs".into(), shown.collect());
    answer.insert("limitExceeded".into(), is_exceeded.into());
    json_response(StatusCode::OK, &answer)
}
