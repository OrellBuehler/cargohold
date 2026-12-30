use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use cargohold_contracts::{
    Drafts, Entity, Error, Result, SanitizedConfig, Toggle,
    db::{CreateMigration, CreatedMigration, PredefinedMigration},
};
use cargohold_migrate::{Code, Created, call, named, write_migration};
use mongodb::{
    IndexModel,
    bson::{Bson, Document, doc, serialize_to_bson},
    error::{Error as MongoError, ErrorKind},
    options::{FindOneAndUpdateOptions, FindOptions, IndexOptions},
};
use tracing::info;

use crate::{
    access::Access,
    schema::{IdKind, Kind, Level, Model, Node},
    values::object_id,
};

const LOCALIZE_STATUS: &str = "localize-status";
const RELATIONSHIPS: &str = "relationships-v2-v3";
const VARIANTS: &str = "sizes-to-variants";
const VERSIONS: &str = "versions-v1-v2";
const AT_ONCE: usize = 100;
const NO_NAMESPACE: i32 = 26;
const INDEX_CONFLICTS: [i32; 2] = [85, 86];
const VARIANT_FIELDS: [&str; 6] = ["filename", "filesize", "height", "mimeType", "url", "width"];

pub(crate) fn create(directory: &Path, args: &CreateMigration) -> Result<CreatedMigration> {
    if args.skip_empty {
        return Ok(CreatedMigration::default());
    }
    let names = [LOCALIZE_STATUS, RELATIONSHIPS, VARIANTS, VERSIONS];
    let source = args.file.as_ref().or(args.migration_name.as_ref());
    let predefined = match source {
        Some(source) => named(&names, source, args.file.is_some())?,
        None => None,
    };
    let blank = || Code::Script(Vec::new());
    let (up, down) = match predefined {
        Some(LOCALIZE_STATUS) => (call("LocalizeStatus"), blank()),
        Some(RELATIONSHIPS) => (call("RelationshipsV2V3"), blank()),
        Some(VARIANTS) => (call("SizesToVariants"), call("VariantsToSizes")),
        Some(VERSIONS) => (call("VersionsV1V2"), blank()),
        _ => (blank(), blank()),
    };
    let name = args.migration_name.as_deref().or(predefined);
    let code = Created {
        snapshot: None,
        up,
        down,
    };
    write_migration(directory, Some(name.unwrap_or("migration")), &code)
}

fn has_localized_status(drafts: Option<&Toggle<Drafts>>) -> bool {
    let drafts = drafts.and_then(Toggle::get);
    drafts.is_some_and(|drafts| drafts.localize_status)
}

fn convert(level: &Level, stored: &mut Document) -> bool {
    let mut is_changed = false;
    for (name, node) in &level.nodes {
        match stored.get_mut(name) {
            Some(Bson::Document(locales)) if node.is_localized => {
                for (_, value) in locales.iter_mut() {
                    is_changed |= convert_value(node, value);
                }
            }
            Some(value) => is_changed |= convert_value(node, value),
            None => {}
        }
    }
    is_changed
}

fn convert_value(node: &Node, value: &mut Bson) -> bool {
    let mut is_changed = false;
    match (&node.kind, value) {
        (_, Bson::Array(values)) => {
            for value in values {
                is_changed |= convert_value(node, value);
            }
        }
        (Kind::Group(level) | Kind::Rows(level), Bson::Document(stored)) => {
            is_changed = convert(level, stored);
        }
        (Kind::Blocks(levels), Bson::Document(stored)) => {
            let level = stored.get_str("blockType").ok();
            if let Some(level) = level.and_then(|slug| levels.get(slug)) {
                is_changed = convert(level, stored);
            }
        }
        (Kind::Related(related), Bson::Document(stored)) if related.is_polymorphic => {
            let kind = stored.get_str("relationTo").ok();
            let kind = kind.and_then(|slug| related.ids.get(slug)).copied();
            if let Some(id) = stored.get_mut("value") {
                is_changed = convert_id(kind, id);
            }
        }
        (Kind::Related(related), value) => is_changed = convert_id(related.only(), value),
        _ => {}
    }
    is_changed
}

fn convert_id(kind: Option<IdKind>, value: &mut Bson) -> bool {
    let id = match (kind, &*value) {
        (Some(IdKind::ObjectId), Bson::String(id)) => object_id(id),
        _ => None,
    };
    id.map(|id| *value = Bson::ObjectId(id)).is_some()
}

fn statuses(versions: &[Document], locales: &[String]) -> Vec<Document> {
    let all = |status: &str| -> Document {
        let locales = locales.iter();
        locales
            .map(|locale| (locale.clone(), status.into()))
            .collect()
    };
    let drafts = all("draft");
    let mut documents: HashMap<String, Document> = HashMap::new();
    let mut found = Vec::with_capacity(versions.len());
    for version in versions {
        let parent = version.get("parent").map(Bson::to_string);
        let current = documents.entry(parent.unwrap_or_default());
        let current = current.or_insert_with(|| drafts.clone());
        let status = version.get_document("version");
        let status = status.and_then(|version| version.get_str("_status"));
        if !version.get_bool("snapshot").unwrap_or_default() {
            match (status, version.get_str("publishedLocale")) {
                (Ok("published"), Ok(locale)) if !locale.is_empty() => {
                    current.insert(locale, "published");
                }
                (Ok("published"), _) => current.extend(all("published")),
                _ => current.extend(drafts.clone()),
            }
        }
        found.push(current.clone());
    }
    found
}

fn main_status(status: &str, versions: &[&Document], max: i64, locales: &[String]) -> Document {
    let published = versions.iter().filter(|version| {
        let status = at_path(version, "version._status").and_then(Bson::as_str);
        status == Some("published")
    });
    let published: Vec<_> = published
        .map(|version| version.get_str("publishedLocale").unwrap_or_default())
        .collect();
    let is_history_cut = max > 0 && versions.len() as i64 >= max;
    let is_unknown = published.is_empty() || published.contains(&"") || is_history_cut;
    let status = |locale: &String| {
        let is_published = is_unknown || published.contains(&locale.as_str());
        match status == "published" && is_published {
            true => "published",
            false => "draft",
        }
    };
    let locales = locales.iter();
    locales
        .map(|locale| (locale.clone(), status(locale).into()))
        .collect()
}

fn rekeyed(path: &str, from: &str, to: &str) -> String {
    match path.strip_prefix(from) {
        Some(rest) if rest.is_empty() || rest.starts_with('.') => format!("{to}{rest}"),
        _ => path.into(),
    }
}

fn rekeyed_value(value: Bson, from: &str, to: &str) -> Bson {
    match value {
        Bson::Document(document) => rekeyed_document(document, from, to).into(),
        Bson::Array(values) => {
            let values = values.into_iter();
            values.map(|value| rekeyed_value(value, from, to)).collect()
        }
        value => value,
    }
}

fn rekeyed_document(document: Document, from: &str, to: &str) -> Document {
    let entries = document.into_iter();
    entries
        .map(|(path, value)| (rekeyed(&path, from, to), rekeyed_value(value, from, to)))
        .collect()
}

fn rekeyed_index(index: IndexModel, from: &str, to: &str) -> IndexModel {
    let mut options = index.options.unwrap_or_default();
    options.name = None;
    options.version = None;
    let mut keys = Document::new();
    for (path, direction) in index.keys {
        match (path.as_str(), &options.weights) {
            ("_fts", Some(weights)) => {
                let texts = weights
                    .keys()
                    .map(|path| (rekeyed(path, from, to), "text".into()));
                keys.extend(texts);
            }
            ("_ftsx", Some(_)) => {}
            _ => {
                keys.insert(rekeyed(&path, from, to), direction);
            }
        }
    }
    for document in [
        &mut options.partial_filter_expression,
        &mut options.weights,
        &mut options.wildcard_projection,
    ] {
        *document = document.take().map(|it| rekeyed_document(it, from, to));
    }
    IndexModel::builder().keys(keys).options(options).build()
}

fn is_same_index(one: &IndexModel, other: &IndexModel) -> bool {
    let plain = |index: &IndexModel| {
        let index = rekeyed_index(index.clone(), "", "");
        let options = index.options.map(|options| serialize_to_bson(&options));
        Some((index.keys, options?.ok()?))
    };
    plain(one).is_some() && plain(one) == plain(other)
}

fn code(error: &MongoError) -> Option<i32> {
    match &*error.kind {
        ErrorKind::Command(error) => Some(error.code),
        _ => None,
    }
}

fn is_unexpected(variants: &Bson, names: &HashSet<&str>) -> bool {
    match variants {
        Bson::Null => false,
        Bson::Document(variants) => variants.iter().any(|(name, variant)| {
            !names.contains(name.as_str())
                || match variant {
                    Bson::Null => false,
                    Bson::Document(variant) => variant
                        .keys()
                        .any(|field| !VARIANT_FIELDS.contains(&field.as_str())),
                    _ => true,
                }
        }),
        _ => true,
    }
}

fn at_path<'d>(document: &'d Document, path: &str) -> Option<&'d Bson> {
    match path.split_once('.') {
        Some((name, rest)) => at_path(document.get_document(name).ok()?, rest),
        None => document.get(path),
    }
}

impl Access<'_> {
    pub async fn migrate_predefined(self, migration: PredefinedMigration) -> Result<()> {
        match migration {
            PredefinedMigration::LocalizeStatus => self.localize_status().await,
            PredefinedMigration::RelationshipsV2V3 => self.convert_relations().await,
            PredefinedMigration::SizesToVariants => self.rename_variants("sizes", "variants").await,
            PredefinedMigration::VariantsToSizes => self.rename_variants("variants", "sizes").await,
            PredefinedMigration::VersionsV1V2 => self.mark_latest_versions().await,
            PredefinedMigration::BlocksAsJson { .. } => Err(Error::internal(
                "The migration blocks-as-json is for SQL databases only.",
            )),
            PredefinedMigration::RowIds { .. } => Err(Error::internal(
                "The migration row-ids is for SQL databases only.",
            )),
        }
    }

    async fn update_each(&self, model: &Model, updates: Vec<(Bson, Document)>) -> Result<()> {
        for updates in updates.chunks(AT_ONCE) {
            let updates = updates.iter();
            let updates =
                updates.map(|(id, set)| doc! { "q": { "_id": id }, "u": { "$set": set } });
            let answer = self
                .command(doc! {
                    "update": &model.collection,
                    "updates": updates.collect::<Vec<_>>(),
                })
                .await?;
            if let Some(error) = answer
                .get_array("writeErrors")
                .ok()
                .and_then(|errors| errors.first())
            {
                return Err(Error::internal(error.to_string()));
            }
        }
        Ok(())
    }

    async fn convert_relations(&self) -> Result<()> {
        let models = &self.storage.models;
        for model in models.all() {
            let filter =
                match models.globals.contains_key(&model.slug) && model.collection == "globals" {
                    true => doc! { "globalType": &model.slug },
                    false => doc! {},
                };
            for page in 0.. {
                let options = FindOptions::builder()
                    .sort(doc! { "_id": 1 })
                    .skip(page * AT_ONCE as u64)
                    .limit(AT_ONCE as i64)
                    .build();
                let found = self.find(model, filter.clone(), options).await?;
                let is_last = found.len() < AT_ONCE;
                let mut updates = Vec::new();
                for mut stored in found {
                    if convert(&model.level, &mut stored)
                        && let Some(id) = stored.remove("_id")
                    {
                        updates.push((id, stored));
                    }
                }
                self.update_each(model, updates).await?;
                if is_last {
                    break;
                }
            }
            info!("Migrated the relations in {}", model.collection);
        }
        Ok(())
    }

    async fn mark_latest_versions(&self) -> Result<()> {
        let models = &self.storage.models;
        let latest = doc! { "$set": { "latest": true } };
        for collection in &self.config().collections {
            let versions = collection.versions.get();
            if !versions.is_some_and(|versions| versions.drafts.is_enabled()) {
                continue;
            }
            let slug = &collection.slug;
            let model = models.collection_versions(slug)?;
            let pipeline = [
                doc! { "$sort": { "updatedAt": -1 } },
                doc! { "$group": {
                    "_id": "$parent",
                    "version": { "$first": "$_id" },
                    "latest": { "$first": "$latest" },
                } },
                doc! { "$match": { "latest": { "$eq": null } } },
                doc! { "$project": { "_id": "$version" } },
            ];
            let found = self.aggregate(model, &pipeline, None).await?;
            let ids: Vec<Bson> = found
                .into_iter()
                .filter_map(|mut version| version.remove("_id"))
                .collect();
            for ids in ids.chunks(AT_ONCE * AT_ONCE) {
                let filter = doc! { "_id": { "$in": ids.to_vec() } };
                self.update_all(model, &filter, &latest, Entity::Collection(slug))
                    .await?;
            }
            info!("Migrated the versions of {slug}");
        }
        for global in &self.config().globals {
            if !global.versions.is_enabled() {
                continue;
            }
            let slug = &global.slug;
            let model = models.global_versions(slug)?;
            let newest = FindOneAndUpdateOptions::builder()
                .sort(doc! { "updatedAt": -1 })
                .build();
            self.change(model, &doc! {}, &latest, newest, Entity::Global(slug))
                .await?;
            info!("Migrated the versions of {slug}");
        }
        Ok(())
    }

    async fn localize_status(&self) -> Result<()> {
        if self.locales().is_empty() {
            info!("The app has no languages, so there is no status per language");
            return Ok(());
        }
        let models = &self.storage.models;
        for collection in &self.config().collections {
            let kept = collection.versions.get();
            if has_localized_status(kept.map(|versions| &versions.drafts)) {
                let slug = &collection.slug;
                let max = kept.map_or(0, |versions| versions.max_per_doc);
                let (model, versions) =
                    (models.collection(slug)?, models.collection_versions(slug)?);
                self.localize_status_of(model, versions, max, doc! {}, Entity::Collection(slug))
                    .await?;
            }
        }
        for global in &self.config().globals {
            let kept = global.versions.get();
            if has_localized_status(kept.map(|versions| &versions.drafts)) {
                let slug = &global.slug;
                let max = kept.map_or(0, |versions| versions.max);
                let (model, versions) = (models.global(slug)?, models.global_versions(slug)?);
                let filter = doc! { "globalType": slug };
                self.localize_status_of(model, versions, max, filter, Entity::Global(slug))
                    .await?;
            }
        }
        Ok(())
    }

    async fn localize_status_of(
        &self,
        model: &Model,
        versions: &Model,
        max: i64,
        filter: Document,
        entity: Entity<'_>,
    ) -> Result<()> {
        let name = &versions.collection;
        let sample = self.find_first(versions, doc! {}, None).await?;
        let status = sample.as_ref().map(|it| at_path(it, "version._status"));
        match status {
            Some(Some(Bson::Document(_))) => {
                info!("Skipping {name}, which has a status per language already");
                return Ok(());
            }
            None | Some(Some(Bson::String(_))) => {}
            _ => {
                return Err(Error::internal(format!(
                    "Migration aborted: version._status field not found or has unexpected format \
                     in {name}. This migration should only run on schemas that have NOT yet been \
                     migrated to per-locale status."
                )));
            }
        }
        let fields = doc! {
            "createdAt": 1, "parent": 1, "publishedLocale": 1, "snapshot": 1, "version._status": 1,
        };
        let options = FindOptions::builder()
            .projection(fields)
            .sort(doc! { "createdAt": 1, "_id": 1 })
            .allow_disk_use(true)
            .build();
        let found = self.find(versions, doc! {}, options).await?;
        let mut history: HashMap<String, Vec<&Document>> = HashMap::new();
        for version in &found {
            let parent = version.get("parent").map(Bson::to_string);
            let versions = history.entry(parent.unwrap_or_default()).or_default();
            versions.push(version);
        }

        let options = FindOptions::builder()
            .projection(doc! { "_status": 1 })
            .build();
        let is_global = matches!(entity, Entity::Global(_));
        let mut updates = Vec::new();
        for mut document in self.find(model, filter, options).await? {
            let (Some(id), Some(Bson::String(status))) =
                (document.remove("_id"), document.remove("_status"))
            else {
                continue;
            };
            let parent = if is_global {
                String::new()
            } else {
                id.to_string()
            };
            let versions = history.get(&parent).map(Vec::as_slice).unwrap_or_default();
            let status = main_status(&status, versions, max, self.locales());
            updates.push((id, doc! { "_status": status }));
        }
        self.update_each(model, updates).await?;

        let statuses = statuses(&found, self.locales());
        let updates = found.iter().zip(statuses).filter_map(|(version, status)| {
            let id = version.get("_id")?.clone();
            Some((id, doc! { "version._status": status }))
        });
        self.update_each(versions, updates.collect()).await?;

        self.remove_all(versions, &doc! { "snapshot": true })
            .await?;
        let filter = doc! { "snapshot": { "$exists": true } };
        let update = doc! { "$unset": { "snapshot": "" } };
        self.update_all(versions, &filter, &update, entity).await?;
        info!("Migrated the status in {} and {name}", model.collection);
        Ok(())
    }

    async fn rename_variants(&self, from: &str, to: &str) -> Result<()> {
        let config: &SanitizedConfig = self.config();
        let models = &self.storage.models;
        let mut targets = Vec::new();
        for collection in &config.collections {
            let Some(upload) = collection.upload.get() else {
                continue;
            };
            let names: HashSet<&str> = upload.variants.iter().map(|it| it.name.as_str()).collect();
            let model = models.collection(&collection.slug)?;
            targets.push((model, from.to_string(), to.to_string(), names.clone()));
            if collection.versions.is_enabled() {
                let model = models.collection_versions(&collection.slug)?;
                let (from, to) = (format!("version.{from}"), format!("version.{to}"));
                targets.push((model, from, to, names));
            }
        }
        // A transaction that has read a collection blocks the creation of its indexes.
        let outside = Access {
            session: None,
            ..*self
        };
        for (model, from, to, names) in &targets {
            let has_source = doc! { from: { "$exists": true } };
            let id = Some(doc! { "_id": 1 });
            if outside
                .find_first(model, has_source, id.clone())
                .await?
                .is_none()
            {
                continue;
            }
            let has_both = doc! { from: { "$exists": true }, to: { "$exists": true } };
            let mut is_used = outside.find_first(model, has_both, id).await?.is_some();
            if !is_used {
                let options = FindOptions::builder().projection(doc! { to: 1 }).build();
                let found = outside
                    .find(model, doc! { to: { "$exists": true } }, options)
                    .await?;
                is_used = found.iter().any(|document| {
                    let variants = at_path(document, to);
                    variants.is_some_and(|variants| is_unexpected(variants, names))
                });
            }
            if is_used {
                return Err(Error::internal(format!(
                    "Cannot run the sizes-to-variants migration because collection \"{}\" contains \
                     both \"{from}\" and \"{to}\" data. Move or rename the existing destination \
                     data before running this migration.",
                    model.collection
                )));
            }
        }
        for (model, from, to, _) in &targets {
            self.rekey_indexes(model, from, to).await?;
        }
        for (model, from, to, _) in &targets {
            let filter = doc! { from: { "$exists": true }, to: { "$exists": false } };
            let update = doc! { "$rename": { from: to } };
            self.update_all(model, &filter, &update, Entity::Collection(&model.slug))
                .await?;
            info!("Renamed {from} to {to} in {}", model.collection);
        }
        Ok(())
    }

    async fn rekey_indexes(&self, model: &Model, from: &str, to: &str) -> Result<()> {
        let collection = self
            .storage
            .database
            .collection::<Document>(&model.collection);
        let list = || async {
            let mut indexes = Vec::new();
            let mut found = collection.list_indexes().await?;
            while found.advance().await? {
                indexes.push(found.deserialize_current()?);
            }
            Ok::<Vec<IndexModel>, MongoError>(indexes)
        };
        let indexes = match list().await {
            Err(error) if code(&error) == Some(NO_NAMESPACE) => return Ok(()),
            indexes => indexes?,
        };
        for index in indexes {
            let options = index.options.clone().unwrap_or_default();
            let IndexOptions {
                name: Some(name),
                weights,
                ..
            } = options
            else {
                continue;
            };
            let is_text = weights.is_some();
            let source = rekeyed_index(index, "", "");
            let wanted = rekeyed_index(source.clone(), from, to);
            if wanted.keys == source.keys {
                continue;
            }
            if is_text {
                collection.drop_index(&name).await?;
                if let Err(error) = collection.create_index(wanted).await {
                    let mut source = source;
                    source.options.get_or_insert_default().name = Some(name);
                    collection.create_index(source).await?;
                    return Err(error.into());
                }
                continue;
            }
            if let Err(error) = collection.create_index(wanted.clone()).await {
                let is_conflict = code(&error).is_some_and(|code| INDEX_CONFLICTS.contains(&code));
                let is_there = is_conflict
                    && list()
                        .await?
                        .iter()
                        .any(|index| is_same_index(index, &wanted));
                if !is_there {
                    return Err(error.into());
                }
            }
            collection.drop_index(name).await?;
        }
        Ok(())
    }
}
