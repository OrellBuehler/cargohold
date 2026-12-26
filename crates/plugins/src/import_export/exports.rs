use std::{collections::HashSet, sync::Arc};

use cargohold_contracts::{
    AfterChangeArgs, BeforeOperationArgs, Collection, CollectionAdmin, ConditionArgs, Config,
    Create, DefaultValue, Document, Endpoint, Error, Field, FieldAdmin, FieldComponents,
    FieldHookArgs, FindById, Label, Operation, OperationArgs, QueueJob, Req, Result, SelectOption,
    Task, TaskArgs, UpdateById, Upload, User, ValidateArgs, Value, collapsible, document, json,
    number, radio, row, select, text, ui,
};
use cargohold_js::{Js, Prop, get_hours, get_minutes, get_seconds, iso_date, now_ms};
use cargohold_local_api::LocalApi;

use super::{
    DEFAULT_BATCH_SIZE, ExportOptions, ImportExportOptions, Limit,
    collections::{Own, OwnCollections, target_slugs},
    component,
    export::{ExportRequest, download, preview, run},
    submitted_values,
};
use crate::translations::translated;

const TASK: &str = "createCollectionExport";

pub(super) fn collections(config: &Config, options: &Arc<ImportExportOptions>) -> OwnCollections {
    let is_on = |slug: &String| {
        let own = options.of_collection(slug);
        !own.is_some_and(|own| own.export.is_disabled())
    };
    let targets = target_slugs(config, options).into_iter().filter(is_on);
    let targets = targets.map(|slug| {
        let options = Arc::new(options.export_of(&slug));
        let change = options.override_collection.clone();
        Own {
            change,
            options,
            slug,
        }
    });
    let locales = locale_options(config);
    let with_drafts = config.collections.iter().filter(|collection| {
        let versions = collection.versions.get();
        versions.is_some_and(|versions| versions.drafts.is_enabled())
    });
    let with_drafts: HashSet<_> = with_drafts
        .map(|collection| collection.slug.clone())
        .collect();
    let with_drafts = Arc::new(with_drafts);
    let change = options.override_export_collection.as_ref();
    OwnCollections::new(targets.collect(), change, |slugs, own| {
        let fields = fields(slugs, own, &locales, &with_drafts);
        collection(slugs, own, options, fields)
    })
}

fn collection(
    slugs: &[String],
    own: &Arc<ExportOptions>,
    options: &Arc<ImportExportOptions>,
    fields: Vec<Field>,
) -> Collection {
    let mut custom = document! {
        "disableDownload": own.disable_download.unwrap_or_default(),
        "disableSave": own.disable_save.unwrap_or_default(),
        "plugin-import-export": { "collectionSlugs": slugs },
    };
    if let Some(format) = own.format {
        custom.insert("format".into(), format.as_str().into());
    }
    let settings = Arc::new(Settings {
        options: options.clone(),
        own: own.clone(),
    });
    let queue = settings.clone();
    let downloads = options.clone();
    let previews = options.clone();
    Collection::new("exports")
        .admin(
            CollectionAdmin::new()
                .component("edit.SaveButton", component("ExportSaveButton"))
                .custom(custom)
                .default_document_layout("table")
                .disable_copy_to_locale(true)
                .group(Label::Hidden)
                .use_as_title("name"),
        )
        .update_access(|_| false)
        .disable_duplicate(true)
        .endpoint(Endpoint::post("/download", move |req: Req| {
            download(req, downloads.clone())
        }))
        .endpoint(Endpoint::post("/export-preview", move |req: Req| {
            preview(req, previews.clone())
        }))
        .fields(fields)
        .before_operation(move |args: BeforeOperationArgs| export_now(args, settings.clone()))
        .after_change(move |args: AfterChangeArgs| queue_export(args, queue.clone()))
        .lock_documents(false)
        .upload(
            Upload::new()
                .files_required_on_create(false)
                .hide_file_input_on_create(true)
                .hide_remove_file(true),
        )
}

pub(super) fn with_component(name: &str) -> FieldAdmin {
    FieldAdmin::new().components(FieldComponents {
        field: Some(component(name).into()),
        ..FieldComponents::default()
    })
}

pub(super) async fn is_known_collection(args: ValidateArgs) -> Option<String> {
    let slug = args.value.as_ref().filter(|slug| slug.is_truthy());
    let Some(slug) = slug.map(Js::to_text) else {
        return Some("Collection is required".into());
    };
    let is_known = args.req.cms.config.collection(&slug).is_some();
    (!is_known).then(|| format!("Collection \"{slug}\" does not exist"))
}

fn locale_options(config: &Config) -> Option<Vec<SelectOption>> {
    let localization = config.settings.localization.as_ref()?;
    let locales = localization.locales.iter();
    let locales = locales.map(|locale| (locale.code.as_str(), locale.label.clone()).into());
    let all = ("all", translated("general:allLocales")).into();
    Some([all].into_iter().chain(locales).collect())
}

pub(super) fn limit_error(limit: Option<f64>, req: &Req) -> Option<String> {
    let limit = limit.filter(|limit| *limit < 0.0)?;
    let vars = document! { "label": req.t("general:value"), "min": 0, "value": limit.to_json() };
    Some(req.t_with("validation:lessThanMin", &vars))
}

fn fields(
    slugs: &[String],
    options: &ExportOptions,
    locales: &Option<Vec<SelectOption>>,
    with_drafts: &Arc<HashSet<String>>,
) -> Vec<Field> {
    let has_limit = |args: ConditionArgs| {
        let limit = args.data.prop("limit").and_then(Value::as_f64);
        limit.is_some_and(|limit| limit != 0.0)
    };
    let has_sort = |args: ConditionArgs| {
        let sort = args.data.prop("sort").and_then(Value::as_str);
        sort.is_some_and(|sort| !sort.trim().is_empty())
    };
    let with_drafts = with_drafts.clone();
    let has_drafts = move |args: ConditionArgs| {
        let slug = args.data.prop("collectionSlug").and_then(Value::as_str);
        slug.is_some_and(|slug| with_drafts.contains(slug))
    };
    let format = options.format.map_or("csv", |format| format.as_str());

    let first_row = row()
        .field(
            select("format", [("csv", "CSV"), ("json", "JSON")])
                .admin(with_component("FormatField").width("33.3333%"))
                .default_value(format)
                .label(translated("plugin-import-export:field-format-label"))
                .required(),
        )
        .field(
            number("limit")
                .admin(
                    with_component("LimitField")
                        .placeholder("No limit")
                        .step(100)
                        .width("33.3333%"),
                )
                .validate(|args: ValidateArgs| {
                    let limit = args.value.filter(Value::is_number);
                    limit_error(limit.map(|limit| limit.to_number()), &args.req)
                })
                .label(translated("plugin-import-export:field-limit-label")),
        )
        .field(
            number("page")
                .admin(
                    with_component("Page")
                        .condition(has_limit)
                        .width("33.3333%"),
                )
                .default_value(1)
                .label(translated("plugin-import-export:field-page-label")),
        );
    let mut second_row = row()
        .field(
            text("sort")
                .admin(with_component("SortBy"))
                .label(translated("plugin-import-export:field-sort-label")),
        )
        .field(
            select("sortOrder", [("asc", "Ascending"), ("desc", "Descending")])
                .admin(with_component("SortOrder").condition(has_sort))
                .label(translated("plugin-import-export:field-sort-order-label")),
        );
    if let Some(locales) = locales {
        second_row = second_row.field(
            select("locale", locales.clone())
                .admin(with_component("LocaleField").width("25%"))
                .default_value("all")
                .label(translated("plugin-import-export:field-locale-label")),
        );
    }
    second_row = second_row.field(
        select(
            "drafts",
            [
                ("yes", translated("general:yes")),
                ("no", translated("general:no")),
            ],
        )
        .admin(FieldAdmin::new().condition(has_drafts).width("25%"))
        .default_value("yes")
        .label(translated("plugin-import-export:field-drafts-label")),
    );
    let selections = [
        (
            "currentSelection",
            translated("plugin-import-export:selectionToUse-currentSelection"),
        ),
        (
            "currentFilters",
            translated("plugin-import-export:selectionToUse-currentFilters"),
        ),
        (
            "all",
            translated("plugin-import-export:selectionToUse-allDocuments"),
        ),
    ];
    let mut slug = text("collectionSlug")
        .admin(with_component("CollectionField"))
        .required()
        .validate(is_known_collection);
    if let Some(first) = slugs.first() {
        slug = slug.default_value(first.as_str());
    }

    let options = collapsible(translated("plugin-import-export:exportOptions"))
        .field(
            text("name")
                .default_value(DefaultValue::function(|_| file_name()))
                .label(translated("plugin-import-export:field-name-label")),
        )
        .field(first_row)
        .field(second_row)
        .field(
            radio("selectionToUse", selections)
                .admin(with_component("SelectionToUseField"))
                .virtual_field(),
        )
        .field(
            text("fields")
                .admin(with_component("FieldsToExport"))
                .has_many(true)
                .label(translated("plugin-import-export:field-fields-label")),
        )
        .field(slug)
        .field(
            json("where")
                .admin(FieldAdmin::new().hidden(true))
                .default_value(json!({}))
                .before_validate(|args: FieldHookArgs| {
                    args.value
                        .filter(|value| !value.is_null())
                        .unwrap_or(json!({}))
                }),
        );
    vec![
        options.into(),
        ui("preview").admin(with_component("ExportPreview")).into(),
    ]
}

pub(super) fn file_name() -> String {
    let now = now_ms();
    let date = iso_date(now).unwrap_or_default();
    let date = date.split_once('T').map_or("", |(date, _)| date);
    let (hours, minutes, seconds) = (get_hours(now), get_minutes(now), get_seconds(now));
    format!("{date}_{hours:02}-{minutes:02}-{seconds:02}")
}

struct Settings {
    options: Arc<ImportExportOptions>,
    own: Arc<ExportOptions>,
}

struct ExportSettings {
    batch_size: i64,
    is_synchronous: bool,
    max_limit: Option<i64>,
}

impl Settings {
    async fn of(&self, slug: &str, req: &Req) -> Result<ExportSettings> {
        let target = self.options.export_of(slug);
        let own = &self.own;
        let batch_size = target
            .batch_size
            .or(own.batch_size)
            .or(self.options.batch_size);
        let is_synchronous = target.disable_jobs_queue.or(own.disable_jobs_queue);
        Ok(ExportSettings {
            batch_size: batch_size.unwrap_or(DEFAULT_BATCH_SIZE),
            is_synchronous: is_synchronous.unwrap_or_default(),
            max_limit: Limit::resolve(target.limit.as_ref(), req).await?,
        })
    }
}

async fn export_now(
    args: BeforeOperationArgs,
    settings: Arc<Settings>,
) -> Result<Option<OperationArgs>> {
    let Ok(mut create) = Create::try_from(args.args) else {
        return Ok(None);
    };
    let slug = create.data.prop("collectionSlug").to_text();
    let own = settings.of(&slug, &args.req).await?;
    if !own.is_synchronous {
        return Ok(None);
    }
    let doc = submitted_values(&create.data);
    let request = ExportRequest {
        batch_size: own.batch_size,
        max_limit: own.max_limit,
        ..ExportRequest::read(&create.data, doc)?
    };
    let user = args.req.user.clone();
    create.file = Some(run(request, user, &args.req, &settings.options).await?);
    Ok(Some(create.into()))
}

async fn queue_export(args: AfterChangeArgs, settings: Arc<Settings>) -> Result<()> {
    let doc = &args.doc;
    let slug = doc.prop("collectionSlug").to_text();
    if args.operation != Operation::Create {
        return Ok(());
    }
    let own = settings.of(&slug, &args.req).await?;
    if own.is_synchronous {
        return Ok(());
    }
    let names = [
        "id",
        "name",
        "collectionSlug",
        "drafts",
        "fields",
        "format",
        "limit",
        "locale",
        "page",
        "sort",
        "where",
    ];
    let mut input: Document = names
        .into_iter()
        .filter_map(|name| Some((name.into(), doc.get(name)?.clone())))
        .collect();
    input.insert("batchSize".into(), own.batch_size.into());
    input.insert(
        "exportCollection".into(),
        args.collection.slug.as_str().into(),
    );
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

pub(super) fn add_user(input: &mut Document, user: Option<&User>) {
    if let Some(user) = user {
        input.insert("userCollection".into(), user.collection().into());
        input.insert(
            "userID".into(),
            user.prop("id").cloned().unwrap_or_default(),
        );
    }
}

pub(super) async fn user_of(input: &Document, req: &Req) -> Result<Option<User>> {
    let (collection, id) = (input.prop("userCollection"), input.prop("userID"));
    if !collection.is_truthy() || !id.is_truthy() {
        return Ok(None);
    }
    let collection = collection.to_text();
    let find = FindById::new(collection.as_str(), id.to_id())
        .override_access(true)
        .req(req);
    let user = req.cms.find_by_id(find).await?;
    Ok(user.map(|user| User::new(&collection, user)))
}

pub(super) fn task(config: &Config, options: &Arc<ImportExportOptions>) -> Task {
    let collections = config.collections.iter().map(|collection| {
        let slug = collection.slug.as_str();
        let label = collection
            .labels
            .as_ref()
            .map(|labels| labels.singular.clone());
        SelectOption::from((slug, label.unwrap_or_else(|| slug.into())))
    });
    let options = options.clone();
    Task::new(TASK)
        .handler(move |args: TaskArgs| run_task(args, options.clone()))
        .input_schema([
            Field::from(text("id").required()),
            text("name").required().into(),
            number("batchSize").into(),
            select("collectionSlug", collections).required().into(),
            select("drafts", [("yes", "Yes"), ("no", "No")]).into(),
            text("exportCollection").required().into(),
            text("fields").has_many(true).into(),
            select("format", [("csv", "CSV"), ("json", "JSON")])
                .required()
                .into(),
            number("limit").into(),
            text("locale").into(),
            number("maxLimit").into(),
            number("page").into(),
            text("sort").into(),
            text("userCollection").into(),
            text("userID").into(),
            json("where").into(),
        ])
}

async fn run_task(args: TaskArgs, options: Arc<ImportExportOptions>) -> Result<Document> {
    let TaskArgs { input, req, .. } = args;
    let id = input.prop("id").to_id();
    let collection = input.prop("exportCollection").to_text();
    let find = FindById::new(collection.as_str(), id.clone())
        .override_access(true)
        .req(&req);
    let doc = req.cms.find_by_id(find).await?;
    let missing = || Error::internal(format!("Export document not found: {id}"));
    let request = ExportRequest::read(&input, doc.ok_or_else(missing)?)?;
    let user = user_of(&input, &req).await?;
    let file = run(request, user, &req, &options).await?;
    let update = UpdateById::new(collection, id, Document::new())
        .file(file)
        .override_access(true)
        .req(&req);
    req.cms.update_by_id(update).await?;
    Ok(Document::new())
}
