use std::sync::Arc;

use bytes::Bytes;
use cargohold_contracts::{
    AfterChangeArgs, Collection, CollectionAdmin, ConditionArgs, Config, Document, Endpoint, Error,
    Field, FieldAdmin, FindById, Label, Operation, QueueJob, Req, Result, SanitizedCollection,
    Task, TaskArgs, UpdateById, Upload, UploadHandlerArgs, Value, checkbox, document, group, json,
    number, select, text, ui,
};
use cargohold_files::file_at;
use cargohold_js::{Js, Prop, log};
use cargohold_local_api::LocalApi;

use super::{
    DEFAULT_BATCH_SIZE, Format, ImportExportOptions, ImportOptions, Limit, VersionStatus,
    collections::{Own, OwnCollections, target_slugs},
    component,
    exports::{add_user, is_known_collection, user_of, with_component},
    import::{ImportRequest, ImportResult, preview, run},
};
use crate::translations::translated;

const TASK: &str = "createCollectionImport";

pub(super) fn collections(config: &Config, options: &Arc<ImportExportOptions>) -> OwnCollections {
    let is_on = |slug: &String| {
        let own = options.of_collection(slug);
        !own.is_some_and(|own| own.import.is_disabled())
    };
    let targets = target_slugs(config, options).into_iter().filter(is_on);
    let targets = targets.map(|slug| {
        let options = Arc::new(options.import_of(&slug));
        let change = options.override_collection.clone();
        Own {
            change,
            options,
            slug,
        }
    });
    let change = options.override_import_collection.as_ref();
    OwnCollections::new(targets.collect(), change, |slugs, own| {
        collection(slugs, own, options)
    })
}

fn collection(
    slugs: &[String],
    own: &Arc<ImportOptions>,
    options: &Arc<ImportExportOptions>,
) -> Collection {
    let settings = Arc::new(Settings {
        options: options.clone(),
        own: own.clone(),
    });
    let queue = settings.clone();
    let previews = options.clone();
    Collection::new("imports")
        .admin(
            CollectionAdmin::new()
                .component("edit.SaveButton", component("ImportSaveButton"))
                .custom(document! { "plugin-import-export": { "collectionSlugs": slugs } })
                .default_document_layout("table")
                .disable_copy_to_locale(true)
                .group(Label::Hidden)
                .use_as_title("filename"),
        )
        .update_access(|_| false)
        .disable_duplicate(true)
        .endpoint(Endpoint::post("/preview-data", move |req: Req| {
            preview(req, previews.clone())
        }))
        .fields(fields(slugs))
        .after_change(move |args: AfterChangeArgs| import_now(args, settings.clone()))
        .after_change(move |args: AfterChangeArgs| queue_import(args, queue.clone()))
        .lock_documents(false)
        .upload(
            Upload::new()
                .files_required_on_create(true)
                .hide_remove_file(true)
                .mime_types(["text/csv", "application/json"]),
        )
}

fn fields(slugs: &[String]) -> Vec<Field> {
    let is_finished = |args: ConditionArgs| {
        let status = args.data.prop("status").and_then(Value::as_str);
        matches!(status, Some("completed" | "partial" | "failed"))
    };
    let has_issues = |args: ConditionArgs| args.sibling_data.prop("issues").to_number() > 0.0;
    let read_only = || FieldAdmin::new().read_only(true);
    let modes = [
        (
            "create",
            translated("plugin-import-export:field-importMode-create-label"),
        ),
        (
            "update",
            translated("plugin-import-export:field-importMode-update-label"),
        ),
        (
            "upsert",
            translated("plugin-import-export:field-importMode-upsert-label"),
        ),
    ];
    let statuses = [
        ("pending", "Pending"),
        ("completed", "Completed"),
        ("partial", "Partial"),
        ("failed", "Failed"),
    ];
    let mut slug = text("collectionSlug")
        .admin(with_component("CollectionField"))
        .label(translated(
            "plugin-import-export:field-collectionSlug-label",
        ))
        .required()
        .validate(is_known_collection);
    if let Some(first) = slugs.first() {
        slug = slug.default_value(first.as_str());
    }
    vec![
        slug.into(),
        select("importMode", modes)
            .label(translated("plugin-import-export:field-importMode-label"))
            .into(),
        text("matchField")
            .admin(
                FieldAdmin::new()
                    .condition(|args| !args.sibling_data.prop("importMode").is("create"))
                    .description(translated(
                        "plugin-import-export:field-matchField-description",
                    )),
            )
            .default_value("id")
            .label(translated("plugin-import-export:field-matchField-label"))
            .into(),
        select("status", statuses)
            .admin(read_only())
            .default_value("pending")
            .label(translated("plugin-import-export:field-status-label"))
            .into(),
        group("summary")
            .admin(FieldAdmin::new().condition(is_finished))
            .field(number("imported").admin(read_only()).label("Imported"))
            .field(number("updated").admin(read_only()).label("Updated"))
            .field(number("total").admin(read_only()).label("Total"))
            .field(number("issues").admin(read_only()).label("Issues"))
            .field(
                json("issueDetails")
                    .admin(read_only().condition(has_issues))
                    .label("Issue Details"),
            )
            .label(translated("plugin-import-export:field-summary-label"))
            .into(),
        ui("preview").admin(with_component("ImportPreview")).into(),
    ]
}

struct Settings {
    options: Arc<ImportExportOptions>,
    own: Arc<ImportOptions>,
}

struct ImportSettings {
    batch_size: i64,
    max_limit: Option<i64>,
    status: VersionStatus,
}

impl Settings {
    fn is_synchronous(&self, slug: &str) -> bool {
        let target = self.options.import_of(slug);
        let is_synchronous = target.disable_jobs_queue.or(self.own.disable_jobs_queue);
        is_synchronous.unwrap_or_default()
    }

    async fn of(&self, slug: &str, req: &Req) -> Result<ImportSettings> {
        let Self { options, own } = self;
        let target = options.import_of(slug);
        let batch_size = target.batch_size.or(own.batch_size).or(options.batch_size);
        let status = target.default_version_status.or(own.default_version_status);
        let status = status.or(options.default_version_status);
        Ok(ImportSettings {
            batch_size: batch_size.unwrap_or(DEFAULT_BATCH_SIZE),
            max_limit: Limit::resolve(target.limit.as_ref(), req).await?,
            status: status.unwrap_or_default(),
        })
    }
}

async fn import_now(args: AfterChangeArgs, settings: Arc<Settings>) -> Result<Option<Document>> {
    let slug = args.doc.prop("collectionSlug").to_text();
    if args.operation != Operation::Create
        || !args.doc.prop("status").is("pending")
        || !settings.is_synchronous(&slug)
    {
        return Ok(None);
    }
    let changes = match import_file(&args, &slug, &settings).await {
        Ok(result) => result.to_changes(),
        Err(error) => {
            log::error(format!(
                "The import {} failed: {error}",
                args.doc.prop("id").to_text()
            ));
            ImportResult::failure(&error)
        }
    };
    let id = args.doc.prop("id").to_id();
    let update = UpdateById::new(args.collection.slug.as_str(), id, changes.clone())
        .override_access(true)
        .req(&args.req);
    if let Err(error) = args.req.cms.update_by_id(update).await {
        log::error(format!("The result of an import was not saved: {error}"));
    }
    let mut doc = args.doc;
    doc.extend(changes);
    Ok(Some(doc))
}

async fn import_file(
    args: &AfterChangeArgs,
    slug: &str,
    settings: &Settings,
) -> Result<ImportResult> {
    let own = settings.of(slug, &args.req).await?;
    let request = ImportRequest {
        batch_size: own.batch_size,
        file: file_of(&args.doc, &args.collection, &args.req).await?,
        max_limit: own.max_limit,
        status: own.status,
        user: args.req.user.clone(),
        ..ImportRequest::read(&args.doc)
    };
    run(request, &args.req, &settings.options).await
}

async fn queue_import(args: AfterChangeArgs, settings: Arc<Settings>) -> Result<()> {
    let slug = args.doc.prop("collectionSlug").to_text();
    if args.operation != Operation::Create || settings.is_synchronous(&slug) {
        return Ok(());
    }
    let own = settings.of(&slug, &args.req).await?;
    let mut input = document! {
        "batchSize": own.batch_size,
        "debug": settings.options.debug,
        "defaultVersionStatus": own.status,
        "importCollection": args.collection.slug,
        "importId": args.doc.prop("id"),
    };
    if let Some(limit) = own.max_limit {
        input.insert("maxLimit".into(), limit.into());
    }
    add_user(&mut input, args.req.user.as_ref());
    let job = QueueJob::new()
        .input(input)
        .task(TASK)
        .override_access(true)
        .req(&args.req);
    args.req.cms.queue(job).await?;
    Ok(())
}

async fn file_of(
    doc: &Document,
    collection: &SanitizedCollection,
    req: &Req,
) -> Result<UploadedFile> {
    let name = doc.prop("filename").to_text();
    let mimetype = doc
        .prop("mimeType")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if mimetype.is_empty() {
        let message = format!("Unable to determine mimetype for file: {name}");
        return Err(Error::internal(message));
    }
    let format = match mimetype {
        "text/csv" => Format::Csv,
        _ => Format::Json,
    };
    Ok(UploadedFile {
        data: read_file(name, doc, collection, req).await?,
        format,
    })
}

#[derive(Default)]
pub(super) struct UploadedFile {
    pub data: Bytes,
    pub format: Format,
}

async fn read_file(
    name: String,
    doc: &Document,
    collection: &SanitizedCollection,
    req: &Req,
) -> Result<Bytes> {
    if let Some(file) = &req.file {
        if !file.data.is_empty() {
            return Ok(file.data.clone());
        }
        if let Some(path) = &file.temp_file_path {
            return Ok(file_at(path).await?.data);
        }
    }
    let slug = &collection.slug;
    let upload = collection.upload.get();
    let upload = upload.ok_or_else(|| Error::internal(format!("{slug} has no files.")))?;
    if !upload.disable_local_storage {
        let folder = upload.static_dir.as_ref().unwrap_or(slug);
        return Ok(file_at(format!("{folder}/{name}")).await?.data);
    }
    for handler in &upload.handlers {
        let args = UploadHandlerArgs {
            req: req.clone(),
            doc: Some(doc.clone()),
            collection: slug.clone(),
            filename: name.clone(),
            prefix: doc.prop("prefix").and_then(Value::as_str).map(Into::into),
            is_original: true,
            transform: false,
            upload_reference: None,
        };
        if let Some(response) = handler.call(args).await?
            && response.status().is_success()
        {
            return response.into_body().collect(usize::MAX).await;
        }
    }
    Err(Error::internal(format!(
        "The file {name} is not available."
    )))
}

pub(super) fn task(options: &Arc<ImportExportOptions>) -> Task {
    let options = options.clone();
    Task::new(TASK)
        .handler(move |args: TaskArgs| run_task(args, options.clone()))
        .input_schema([
            Field::from(text("importId").required()),
            text("importCollection").required().into(),
            text("userID").into(),
            text("userCollection").into(),
            number("batchSize").into(),
            checkbox("debug").into(),
            select("defaultVersionStatus", ["draft", "published"]).into(),
            number("maxLimit").into(),
        ])
}

async fn run_task(args: TaskArgs, options: Arc<ImportExportOptions>) -> Result<Document> {
    let TaskArgs { input, req, .. } = args;
    let id = input.prop("importId").to_id();
    let slug = input.prop("importCollection").to_text();
    let find = FindById::new(slug.as_str(), id.clone())
        .override_access(true)
        .req(&req);
    let doc = req.cms.find_by_id(find).await?;
    let doc = doc.ok_or_else(|| Error::internal(format!("Import document not found: {id}")))?;
    let collection = req.cms.collection(&slug)?.clone();

    let number = |name: &str| input.prop(name).and_then(Value::as_i64);
    let request = ImportRequest {
        batch_size: number("batchSize").unwrap_or(DEFAULT_BATCH_SIZE),
        file: file_of(&doc, &collection, &req).await?,
        max_limit: number("maxLimit"),
        status: VersionStatus::read(input.prop("defaultVersionStatus")).unwrap_or_default(),
        user: user_of(&input, &req).await?,
        ..ImportRequest::read(&doc)
    };
    let result = run(request, &req, &options).await?;
    let update = UpdateById::new(slug, id, result.to_changes())
        .override_access(true)
        .req(&req);
    req.cms.update_by_id(update).await?;
    Ok(document! {
        "errors": result.errors,
        "imported": result.imported,
        "total": result.total,
        "updated": result.updated,
    })
}
