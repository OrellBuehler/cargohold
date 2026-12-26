use std::collections::HashMap;

use cargohold_contracts::{Collection, Config, SyncFunction, json};

use super::{
    ImportExportOptions,
    fields::{CUSTOM, object_at},
};

type Override = SyncFunction<Collection, Collection>;

pub(super) struct Own<O> {
    pub change: Option<Override>,
    pub options: O,
    pub slug: String,
}

pub(super) struct OwnCollections {
    pub all: Vec<Collection>,
    slugs: HashMap<String, String>,
}

impl OwnCollections {
    pub(super) fn new<O: Default>(
        targets: Vec<Own<O>>,
        change: Option<&Override>,
        create: impl Fn(&[String], &O) -> Collection,
    ) -> Self {
        let change = |collection| match change {
            Some(change) => change.call(collection),
            None => collection,
        };
        let mut slugs: Vec<_> = targets.iter().map(|target| target.slug.clone()).collect();
        let default = create(&slugs, &O::default());
        let slug = change(default.clone()).slug;

        let mut others = Vec::new();
        let mut other_slugs = HashMap::new();
        let mut of_default = Vec::new();
        for target in targets {
            let Some(own_change) = target.change else {
                continue;
            };
            let own = create(std::slice::from_ref(&target.slug), &target.options);
            let changed = own_change.call(own.clone());
            if changed.slug == slug {
                of_default.push((own, own_change));
            } else {
                other_slugs.insert(target.slug, changed.slug.clone());
                others.push(changed);
            }
        }

        let base = of_default.last().map_or(default, |(own, _)| own.clone());
        let changes = of_default.iter().map(|(_, change)| change);
        let mut base = changes.fold(change(base), |collection, change| change.call(collection));
        slugs.retain(|slug| !other_slugs.contains_key(slug));
        let custom = object_at(&mut base.admin.custom, CUSTOM);
        custom.insert("collectionSlugs".into(), json!(slugs));

        let mut all = vec![base];
        all.extend(others);
        Self {
            all,
            slugs: other_slugs,
        }
    }

    pub(super) fn slug_for(&self, target: &str) -> &str {
        self.slugs.get(target).unwrap_or(&self.all[0].slug)
    }
}

pub(super) fn target_slugs(config: &Config, options: &ImportExportOptions) -> Vec<String> {
    if options.collections.is_empty() {
        let collections = config.collections.iter();
        return collections
            .map(|collection| collection.slug.clone())
            .collect();
    }
    let collections = options.collections.iter();
    collections
        .map(|collection| collection.slug.clone())
        .collect()
}
