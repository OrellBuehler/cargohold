mod reindex;
mod sync;

use std::sync::Arc;

use cargohold_contracts::{
    AfterChangeArgs, BeforeDeleteArgs, Collection, CollectionAdmin, ComponentConfig, Config,
    Delete, Document, Endpoint, FieldAdmin, FieldComponents, Function, IntoFunction, Labels,
    Locale, Plugin, Position, Req, Value, document, field, json, number, relationship, text, ui,
};
use cargohold_local_api::LocalApi;
use indexmap::IndexMap;

use crate::options::options;

options! {
    pub struct SearchOptions {
        before_sync: async fn(BeforeSyncArgs) -> Option<Document>,
        collections: Vec<String>,
        default_priorities: IndexMap<String, Priority>,
        delete_drafts: Option<bool>,
        localize: Option<bool>,
        reindex_batch_size: Option<i64>,
        search_overrides: fn(Collection) -> Collection,
        skip_sync: async fn(SkipSyncArgs) -> bool,
        sync_drafts: bool,
    }
}

impl SearchOptions {
    pub fn default_priority(
        mut self,
        collection: impl Into<String>,
        priority: impl Into<Priority>,
    ) -> Self {
        self.default_priorities
            .insert(collection.into(), priority.into());
        self
    }
}

#[derive(Clone, Debug)]
pub enum Priority {
    Function(Function<Document, Value>),
    Number(f64),
}

impl Priority {
    pub fn function<M>(function: impl IntoFunction<Document, Value, M>) -> Self {
        Self::Function(function.into_function())
    }
}

impl From<i32> for Priority {
    fn from(priority: i32) -> Self {
        Self::Number(priority.into())
    }
}

impl From<f64> for Priority {
    fn from(priority: f64) -> Self {
        Self::Number(priority)
    }
}

#[derive(Clone, Debug)]
pub struct BeforeSyncArgs {
    pub collection_slug: String,
    pub original_doc: Document,
    pub req: Req,
    pub search_doc: Document,
}

#[derive(Clone, Debug)]
pub struct SkipSyncArgs {
    pub collection_slug: String,
    pub doc: Document,
    pub locale: Option<Locale>,
    pub req: Req,
}

#[derive(Debug)]
struct Search {
    options: SearchOptions,
    slug: String,
    checks_create: bool,
    checks_read: bool,
}

pub fn search_plugin(options: SearchOptions) -> Plugin {
    Plugin::new(move |mut config: Config| {
        let is_localized = config.settings.localization.is_some();
        let is_localized = options.localize.unwrap_or(is_localized);
        let (search, collection) = search_collection(&config, options.clone(), is_localized);
        let search = Arc::new(search);
        for collection in &mut config.collections {
            if options.collections.contains(&collection.slug) {
                add_hooks(collection, &search);
            }
        }
        let own = search.clone();
        let reindex = Endpoint::post("/reindex", move |req: Req| {
            let search = own.clone();
            async move { reindex::reindex(&search, req).await }
        });
        config.collection(collection.endpoint(reindex))
    })
    .slug("@payloadcms/plugin-search")
}

fn add_hooks(collection: &mut Collection, search: &Arc<Search>) {
    let own = search.clone();
    let sync = Function::new(move |args: AfterChangeArgs| {
        let search = own.clone();
        async move { sync::after_change(&search, args).await }
    });
    let slug = search.slug.clone();
    let delete = Function::new(move |args: BeforeDeleteArgs| {
        let of_doc = field("doc.relationTo")
            .equals(args.collection.slug.as_str())
            .and(field("doc.value").equals(args.id));
        let slug = slug.clone();
        async move {
            let delete = Delete::new(slug.as_str())
                .depth(0)
                .filter(of_doc)
                .override_access(true)
                .req(&args.req);
            if let Err(error) = args.req.cms.delete(delete).await {
                tracing::error!("Error deleting {slug} doc. {error}");
            }
        }
    });
    collection.hooks.after_change.push(sync);
    collection.hooks.before_delete.push(delete);
}

fn search_collection(
    config: &Config,
    options: SearchOptions,
    is_localized: bool,
) -> (Search, Collection) {
    let sidebar = || FieldAdmin::new().position(Position::Sidebar);
    let mut title = text("title").admin(FieldAdmin::new().read_only(true));
    title.base.localized = is_localized;
    let collection = Collection::new("search")
        .admin(
            CollectionAdmin::new()
                .default_columns(["title"])
                .description(
                    "This is a collection of automatically created search results. These results are used by the global site search and will be updated automatically as documents in the CMS are created or updated.",
                )
                .enable_rich_text_relationship(false)
                .use_as_title("title"),
        )
        .authorship(false)
        .field(title)
        .field(number("priority").admin(sidebar()))
        .field(
            relationship("doc", options.collections.clone())
                .admin(sidebar().read_only(true))
                .index()
                .max_depth(0)
                .required(),
        )
        .field(ui("docUrl").admin(sidebar().components(FieldComponents {
            field: Some(ComponentConfig { path: "@payloadcms/plugin-search/client#LinkToDoc".into(), ..ComponentConfig::default() }.into()),
            ..FieldComponents::default()
        })))
        .labels(Labels::new("Search Result", "Search Results"))
        .versions(false);
    let mut collection = match &options.search_overrides {
        Some(change) => change.call(collection),
        None => collection,
    };
    let search = Search {
        checks_create: collection.access.create.is_some(),
        checks_read: collection.access.read.is_some(),
        options,
        slug: collection.slug.clone(),
    };
    if !search.checks_create {
        collection = collection.create_access(|_| false);
    }
    if !search.checks_read {
        collection = collection.read_access(|_| true);
    }
    let has_actions = collection
        .admin
        .components
        .get("views")
        .and_then(|views| views.get("list")?.get("actions"))
        .is_some();
    if !has_actions {
        let button = reindex_button(config, &search);
        collection.admin = collection.admin.add_component("views.list.actions", button);
    }
    (search, collection)
}

fn reindex_button(config: &Config, search: &Search) -> ComponentConfig {
    let collections = &search.options.collections;
    let labels = config
        .collections
        .iter()
        .filter(|collection| collections.contains(&collection.slug))
        .filter_map(|one| Some((one.slug.clone(), json!(one.labels.as_ref()?))));
    let labels: Document = labels.collect();
    ComponentConfig {
        path: "@payloadcms/plugin-search/client#ReindexButton".into(),
        server_props: Some(document! {
            "collectionLabels": labels,
            "searchCollections": collections,
            "searchSlug": search.slug,
        }),
        ..ComponentConfig::default()
    }
}
