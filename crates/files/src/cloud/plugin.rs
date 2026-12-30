use std::sync::Arc;

use cargohold_contracts::{
    AllowedUrl, Cms, Collection, Config, Function, Plugin, Result, SkipSafeFetch, StorageAdapter,
    Toggle, UploadHandlerArgs, UploadInstructions, Value, document,
};
use indexmap::IndexMap;

use super::{
    CloudAdapter, CloudCollection, CloudFolder, Location,
    fields::cloud_fields,
    hooks::{normalize_prefix, prefixed_urls, public_original_url, select_locations},
};

#[derive(Clone)]
pub struct CloudStorage {
    pub collections: IndexMap<String, CloudCollection>,
    pub is_enabled: bool,
    pub uses_composite_prefixes: bool,
}

impl Default for CloudStorage {
    fn default() -> Self {
        Self {
            collections: IndexMap::new(),
            is_enabled: true,
            uses_composite_prefixes: false,
        }
    }
}

impl CloudStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn collection(mut self, slug: impl Into<String>, options: CloudCollection) -> Self {
        self.collections.insert(slug.into(), options);
        self
    }

    pub fn collections_with<'a>(
        mut self,
        collections: impl IntoIterator<Item = (&'a String, &'a CloudCollection)>,
        adapter: Arc<dyn CloudAdapter>,
    ) -> Self {
        for (slug, collection) in collections {
            let mut options = collection.clone();
            options.adapter = self.is_enabled.then(|| adapter.clone());
            self.collections.insert(slug.clone(), options);
        }
        self
    }

    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }

    pub fn use_composite_prefixes(mut self, uses: bool) -> Self {
        self.uses_composite_prefixes = uses;
        self
    }

    pub fn plugin(self) -> Plugin {
        Plugin::new(move |config: Config| self.apply(config))
    }

    pub fn apply(&self, mut config: Config) -> Result<Config> {
        let mut adapters: Vec<Arc<dyn CloudAdapter>> = Vec::new();
        for collection in std::mem::take(&mut config.collections) {
            let Some(options) = self.collections.get(&collection.slug) else {
                config.collections.push(collection);
                continue;
            };
            let location = options.adapter.as_ref().map(|adapter| Location {
                adapter: adapter.clone(),
                collection: collection.slug.clone(),
                file_url: options.file_url.clone(),
                folder: CloudFolder::new(options.prefix.as_str(), self.uses_composite_prefixes),
                is_public: options.disable_payload_access_control,
            });
            let mut collection = collection;
            if self.is_enabled && location.is_none() {
                config.collections.push(collection);
                continue;
            }
            collection.fields = cloud_fields(
                collection.fields,
                collection.upload.get(),
                location.as_ref(),
                options,
                self.uses_composite_prefixes,
            );
            if let Some(location) = location.filter(|_| self.is_enabled) {
                add_admin_handler(&mut config, &collection, &location);
                adapters.push(location.adapter.clone());
                extend(&mut collection, options, location);
            }
            config.collections.push(collection);
        }
        if self.is_enabled {
            let next = config.settings.on_init.take();
            config = config.on_init(move |cms: Cms| {
                let (adapters, next) = (adapters.clone(), next.clone());
                async move {
                    for adapter in adapters {
                        adapter.init().await?;
                    }
                    match next {
                        Some(next) => next.call(cms).await,
                        None => Ok(()),
                    }
                }
            });
        }
        Ok(config)
    }
}

impl StorageAdapter for CloudStorage {
    fn name(&self) -> &str {
        "cloud-storage"
    }

    fn init(&self, config: Config) -> Result<Config> {
        self.apply(config)
    }
}

fn direct_uploads(collection: &Collection, location: &Location) -> Option<UploadInstructions> {
    let upload = collection.upload.get();
    if upload.is_some_and(|upload| upload.remove_metadata) {
        return None;
    }
    let Location {
        adapter, folder, ..
    } = location;
    adapter.upload_instructions(collection, folder)
}

fn add_admin_handler(config: &mut Config, collection: &Collection, location: &Location) {
    let Some(handler) = location.adapter.admin_handler() else {
        return;
    };
    let instructions = direct_uploads(collection, location);
    let admin = &mut config.settings.admin;
    if instructions.is_none() {
        let component = document! { "type": "component", "path": handler.path.as_str() };
        admin.dependencies.insert(handler.path, component.into());
        return;
    }
    let prefix = Some(location.folder.prefix.as_str()).filter(|prefix| !prefix.is_empty());
    let mut props = document! {
        "collectionSlug": collection.slug.as_str(),
        "props": handler.props,
    };
    props.extend(prefix.map(|prefix| ("prefix".into(), prefix.into())));
    let providers = admin.components.entry("providers");
    if let Value::Array(providers) = providers.or_insert_with(|| Vec::<Value>::new().into()) {
        let provider = document! { "clientProps": props, "path": handler.path };
        providers.push(provider.into());
    }
}

fn is_development() -> bool {
    std::env::var("NODE_ENV").is_ok_and(|value| matches!(&*value, "development" | "test"))
}

fn with_localhost(own: Option<SkipSafeFetch>) -> Option<SkipSafeFetch> {
    let localhost = || AllowedUrl {
        hostname: "localhost".into(),
        ..AllowedUrl::default()
    };
    match own {
        Some(SkipSafeFetch::Always(true)) => own,
        Some(SkipSafeFetch::For(mut urls)) => {
            if is_development() && !urls.contains(&localhost()) {
                urls.push(localhost());
            }
            Some(SkipSafeFetch::For(urls))
        }
        _ if is_development() => Some(SkipSafeFetch::For(vec![localhost()])),
        _ => Some(SkipSafeFetch::Always(false)),
    }
}

fn extend(collection: &mut Collection, options: &CloudCollection, location: Location) {
    let instructions = direct_uploads(collection, &location);
    let hooks = &mut collection.hooks;
    hooks
        .before_change
        .push(normalize_prefix(location.folder.clone()));
    if location.is_public {
        hooks.after_read.push(public_original_url(location.clone()));
    } else if location.folder.is_composite && location.file_url.is_none() {
        hooks.after_change.push(prefixed_urls());
    }
    collection.select = Some(select_locations(collection.select.take()));

    let mut upload = match std::mem::take(&mut collection.upload) {
        Toggle::Enabled(upload) => upload,
        _ => Default::default(),
    };
    upload.adapter = Some(location.adapter.name().into());
    upload.disable_local_storage = options.disable_local_storage.unwrap_or(true);
    upload.skip_safe_fetch = with_localhost(upload.skip_safe_fetch.take());
    upload.upload_instructions = instructions.or(upload.upload_instructions);
    upload.file_store = Some(location.clone().into());
    upload
        .handlers
        .push(Function::new(move |args: UploadHandlerArgs| {
            let location = location.clone();
            async move {
                let is_internal = args.upload_reference.is_some() || args.transform;
                if location.is_public && !is_internal {
                    return Ok(None);
                }
                let Location {
                    adapter, folder, ..
                } = &location;
                adapter.serve(folder, args).await.map(Some)
            }
        }));
    collection.upload = Toggle::Enabled(upload);
}
