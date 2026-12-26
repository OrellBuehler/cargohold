mod collections;
mod columns;
mod csv;
mod export;
mod exports;
mod fields;
mod flatten;
mod import;
mod imports;
#[cfg(test)]
mod tests;
mod unflatten;

use std::{collections::HashSet, sync::Arc};

use cargohold_contracts::{
    Collection, Component, Config, Document, Function, IntoFunction, Plugin, Req, Result, Toggle,
    Value, document, json,
};
use cargohold_js::{Js, Prop, read_json};
use serde::{Deserialize, Serialize};

pub use fields::{FieldTransformArgs, ImportExportField};
pub use import::{ImportIssue, ImportResult};

use crate::{options::options, translations::add_translations_of_languages};
use fields::{CUSTOM, disabled_paths, object_at};

const DEFAULT_BATCH_SIZE: i64 = 100;
const DEFAULT_PREVIEW_LIMIT: i64 = 10;
const MAX_PREVIEW_LIMIT: i64 = 100;

macro_rules! names {
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$attr:meta])* $variant:ident = $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name {
            $($(#[$attr])* $variant,)+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            fn read(name: impl Js) -> Option<Self> {
                match name.to_text().as_str() {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

names! {
    #[derive(Default)]
    pub enum Format {
        #[default]
        Csv = "csv",
        Json = "json",
    }
}

names! {
    #[derive(Default)]
    pub enum VersionStatus {
        Draft = "draft",
        #[default]
        Published = "published",
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Limit {
    Fixed(i64),
    Function(Function<LimitArgs, i64>),
}

#[derive(Clone, Debug)]
pub struct LimitArgs {
    pub req: Req,
}

impl Limit {
    pub fn function<M>(function: impl IntoFunction<LimitArgs, i64, M>) -> Self {
        Self::Function(function.into_function())
    }

    async fn resolve(limit: Option<&Self>, req: &Req) -> Result<Option<i64>> {
        Ok(match limit {
            None => None,
            Some(Self::Fixed(limit)) => Some(*limit),
            Some(Self::Function(limit)) => Some(limit.call(LimitArgs { req: req.clone() }).await?),
        })
    }
}

impl From<i64> for Limit {
    fn from(limit: i64) -> Self {
        Self::Fixed(limit)
    }
}

#[derive(Clone, Debug)]
pub struct ExportBatchArgs {
    pub batch_number: i64,
    pub data: Vec<Document>,
    pub export_doc: Arc<Document>,
    pub format: Format,
    pub original_data: Arc<Vec<Document>>,
    pub req: Req,
    pub total_batches: i64,
}

#[derive(Clone, Debug)]
pub struct ImportBatchArgs {
    pub batch_number: i64,
    pub data: Vec<Document>,
    pub format: Format,
    pub import_doc: Arc<Document>,
    pub original_data: Arc<Vec<Document>>,
    pub req: Req,
    pub total_batches: i64,
}

#[derive(Clone, Debug)]
pub struct ImportedBatchArgs {
    pub batch_number: i64,
    pub format: Format,
    pub import_doc: Arc<Document>,
    pub original_data: Arc<Vec<Document>>,
    pub req: Req,
    pub result: ImportResult,
    pub total_batches: i64,
}

options! {
    pub struct ExportOptions {
        after: async fn(ExportBatchArgs) -> (),
        batch_size: Option<i64>,
        before: async fn(ExportBatchArgs) -> Vec<Document>,
        disable_download: Option<bool>,
        disable_jobs_queue: Option<bool>,
        disable_save: Option<bool>,
        format: Option<Format>,
        limit: Option<Limit>,
        override_collection: fn(Collection) -> Collection,
    }
}

options! {
    pub struct ImportOptions {
        after: async fn(ImportedBatchArgs) -> (),
        batch_size: Option<i64>,
        before: async fn(ImportBatchArgs) -> Vec<Document>,
        default_version_status: Option<VersionStatus>,
        disable_jobs_queue: Option<bool>,
        limit: Option<Limit>,
        override_collection: fn(Collection) -> Collection,
    }
}

impl From<ExportOptions> for Toggle<ExportOptions> {
    fn from(options: ExportOptions) -> Self {
        Self::Enabled(options)
    }
}

impl From<ImportOptions> for Toggle<ImportOptions> {
    fn from(options: ImportOptions) -> Self {
        Self::Enabled(options)
    }
}

#[derive(Clone, Debug)]
pub struct ImportExportCollection {
    pub slug: String,
    pub export: Toggle<ExportOptions>,
    pub import: Toggle<ImportOptions>,
}

impl ImportExportCollection {
    pub fn new(slug: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            export: Toggle::Unset,
            import: Toggle::Unset,
        }
    }

    pub fn export(mut self, export: impl Into<Toggle<ExportOptions>>) -> Self {
        self.export = export.into();
        self
    }

    pub fn import(mut self, import: impl Into<Toggle<ImportOptions>>) -> Self {
        self.import = import.into();
        self
    }
}

impl From<&str> for ImportExportCollection {
    fn from(slug: &str) -> Self {
        Self::new(slug)
    }
}

options! {
    pub struct ImportExportOptions {
        batch_size: Option<i64>,
        collections: Vec<ImportExportCollection>,
        debug: bool,
        default_version_status: Option<VersionStatus>,
        export_limit: Option<Limit>,
        import_limit: Option<Limit>,
        override_export_collection: fn(Collection) -> Collection,
        override_import_collection: fn(Collection) -> Collection,
    }
}

impl ImportExportOptions {
    fn of_collection(&self, slug: &str) -> Option<&ImportExportCollection> {
        self.collections.iter().rfind(|own| own.slug == slug)
    }

    fn has_collection(&self, slug: &str) -> bool {
        self.collections.is_empty() || self.of_collection(slug).is_some()
    }

    fn export_of(&self, slug: &str) -> ExportOptions {
        let own = self.of_collection(slug).and_then(|own| own.export.get());
        let mut options = own.cloned().unwrap_or_default();
        if self.has_collection(slug) {
            options.limit = options.limit.or_else(|| self.export_limit.clone());
        }
        options
    }

    fn import_of(&self, slug: &str) -> ImportOptions {
        let own = self.of_collection(slug).and_then(|own| own.import.get());
        let mut options = own.cloned().unwrap_or_default();
        if self.has_collection(slug) {
            options.limit = options.limit.or_else(|| self.import_limit.clone());
        }
        options
    }
}

pub fn import_export_plugin(options: ImportExportOptions) -> Plugin {
    let options = Arc::new(options);
    Plugin::new(move |config: Config| extend(config, &options))
        .slug("@payloadcms/plugin-import-export")
}

fn component(name: &str) -> String {
    format!("@payloadcms/plugin-import-export/rsc#{name}")
}

fn extend(mut config: Config, options: &Arc<ImportExportOptions>) -> Config {
    let exports = exports::collections(&config, options);
    let imports = imports::collections(&config, options);

    let own = [&exports, &imports];
    let own_slugs = own
        .iter()
        .flat_map(|own| own.all.iter().map(|own| own.slug.clone()));
    let own_slugs: HashSet<_> = own_slugs.collect();
    let is_target = |collection: &&mut Collection| {
        !own_slugs.contains(&collection.slug) && options.has_collection(&collection.slug)
    };
    for collection in config.collections.iter_mut().filter(is_target) {
        let slug = &collection.slug;
        let export = exports.slug_for(slug);
        let import = imports.slug_for(slug);
        add_to_target(collection, options, export, import);
    }

    for collection in exports.all.into_iter().chain(imports.all) {
        if !config
            .collections
            .iter()
            .any(|other| other.slug == collection.slug)
        {
            config.collections.push(collection);
        }
    }

    let admin = std::mem::take(&mut config.settings.admin);
    config.settings.admin = admin.add_component("providers", component("ImportExportProvider"));
    let tasks = [exports::task(&config, options), imports::task(options)];
    config.settings.jobs.tasks.extend(tasks);
    add_translations_of_languages(
        &mut config,
        include_str!("../../translations/import-export.json"),
    );
    config
}

fn add_to_target(
    collection: &mut Collection,
    options: &ImportExportOptions,
    export_slug: &str,
    import_slug: &str,
) {
    let slug = collection.slug.clone();
    let own = options.of_collection(&slug);
    let mut admin = std::mem::take(&mut collection.admin);
    if !own.is_some_and(|own| own.export.is_disabled()) {
        let props = document! { "collectionSlug": slug, "exportCollectionSlug": export_slug };
        let item = Component::with_props(component("ExportListMenuItem"), props);
        admin = admin.add_component("listMenuItems", item);
    }
    if !own.is_some_and(|own| own.import.is_disabled()) {
        let props = document! { "collectionSlug": slug, "importCollectionSlug": import_slug };
        let item = Component::with_props(component("ImportListMenuItem"), props);
        admin = admin.add_component("listMenuItems", item);
    }

    let export = options.export_of(&slug);
    let import = options.import_of(&slug);
    let for_panel = json!({
        "disabledFields": disabled_paths(&collection.fields),
        "exportFormat": export.format,
        "disableSave": export.disable_save,
        "disableDownload": export.disable_download,
    });
    extend_custom(&mut admin.custom, for_panel);
    collection.admin = admin;

    let hooks = |after: Value, before: Value| {
        let mut hooks = document! { "after": after, "before": before };
        hooks.retain(|_, hook| !hook.is_null());
        (!hooks.is_empty()).then_some(hooks)
    };
    let for_server = json!({
        "exportLimit": export.limit,
        "exportDisableJobsQueue": export.disable_jobs_queue,
        "exportBatchSize": export.batch_size,
        "importLimit": import.limit,
        "importDisableJobsQueue": import.disable_jobs_queue,
        "importBatchSize": import.batch_size,
        "defaultVersionStatus": import.default_version_status,
        "exportHooks": hooks(json!(export.after), json!(export.before)),
        "importHooks": hooks(json!(import.after), json!(import.before)),
    });
    extend_custom(&mut collection.custom, for_server);
}

fn extend_custom(custom: &mut Document, settings: Value) {
    let own = object_at(custom, CUSTOM);
    if let Value::Object(settings) = settings {
        own.extend(settings.into_iter().filter(|(_, value)| !value.is_null()));
    }
}

struct PreviewRequest {
    data: Document,
    form: Arc<Document>,
    limit: i64,
    page: i64,
}

impl PreviewRequest {
    async fn read(req: &Req) -> Result<Self> {
        let data = match read_json(req).await? {
            Value::Object(data) => data,
            _ => Document::new(),
        };
        let number = |name: &str, default: i64| match data.prop(name).to_number() {
            number if number.is_nan() => default,
            number => number as i64,
        };
        let form = data.prop("formData").and_then(Value::as_object);
        Ok(Self {
            form: Arc::new(form.map(submitted_values).unwrap_or_default()),
            limit: number("previewLimit", DEFAULT_PREVIEW_LIMIT).clamp(1, MAX_PREVIEW_LIMIT),
            page: number("previewPage", 1).max(1),
            data,
        })
    }

    fn collection(&self) -> String {
        self.data.prop("collectionSlug").to_text()
    }

    fn pages(&self, total: i64) -> i64 {
        (total + self.limit - 1) / self.limit
    }

    fn start(&self) -> i64 {
        (self.page - 1).saturating_mul(self.limit)
    }

    fn answer(&self, total: i64, max_limit: Option<i64>) -> Document {
        let pages = self.pages(total);
        let mut answer = document! {
            "hasNextPage": self.page < pages,
            "hasPrevPage": self.page > 1,
            "limit": self.limit,
            "page": self.page,
            "totalDocs": total,
            "totalPages": pages,
        };
        if let Some(limit) = max_limit {
            answer.insert("maxLimit".into(), limit.into());
        }
        answer
    }
}

fn submitted_values(form: &Document) -> Document {
    let mut values = form.clone();
    values.retain(|name, _| !matches!(name.as_str(), "createdAt" | "id" | "updatedAt"));
    values
}
