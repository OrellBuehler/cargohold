use cargohold_contracts::{
    BlockRef, Document, EntityConfig, Field, FieldKind, FilterLocalesArgs, FindGlobalVersionById,
    FindGlobalVersions, FindVersionById, FindVersions, Id, Locale, Node, Page, Req, Result,
    SanitizedConfig, Select, Sort, Value, Where, field, json,
};
use cargohold_fields::js::to_number;
use tracing::error;

use crate::{
    columns::editor,
    component::{self, Props, panel},
    entity::{collection, has_drafts},
    join::both,
    schema::Paths,
};

const MARKS: [&str; 5] = [
    "id",
    "publishedLocale",
    "updatedAt",
    "version._status",
    "version.updatedAt",
];

pub(super) struct Versions<'a> {
    pub(super) req: &'a Req,
    pub(super) entity: &'a EntityConfig,
    pub(super) id: Option<&'a Id>,
    pub(super) has_published: bool,
}

struct Search<'a> {
    filters: Vec<Where>,
    depth: i64,
    limit: Option<i64>,
    page: Option<i64>,
    sort: Option<&'a str>,
}

fn summary(version: &Document) -> Value {
    let inner = version.get("version").and_then(Value::as_object);
    let mut summary = Document::new();
    for key in ["id", "publishedLocale", "updatedAt"] {
        if let Some(value) = version.get(key).filter(|value| !value.is_null()) {
            summary.insert(key.into(), value.clone());
        }
    }
    let mut own = Document::new();
    for key in ["_status", "updatedAt"] {
        if let Some(value) = inner.and_then(|inner| inner.get(key)) {
            own.insert(key.into(), value.clone());
        }
    }
    summary.insert("version".into(), own.into());
    summary.into()
}

fn number(value: Option<&Value>) -> Option<i64> {
    let value = value.filter(|value| !value.is_null() && *value != "")?;
    let number = to_number(value);
    number.is_finite().then_some(number as i64)
}

impl Versions<'_> {
    fn in_locale(&self, all: bool) -> Req {
        if !all || self.req.cms.config.localization.is_none() {
            return self.req.clone();
        }
        self.req.with(|parts| parts.locale = Some(Locale::All))
    }

    async fn search(&self, search: Search<'_>, all: bool) -> Option<Page> {
        let req = self.in_locale(all);
        let operations = &self.req.cms.operations;
        let slug = self.entity.slug();
        let mut filters = search.filters;
        let sort = search.sort.map(Sort::from);
        let is_summary = search.depth == 0;
        let mut select = Document::new();
        for name in MARKS {
            match name.split_once('.') {
                Some((parent, name)) => {
                    let parent = select.entry(parent).or_insert_with(|| json!({}));
                    parent[name] = true.into();
                }
                None => {
                    select.insert(name.into(), true.into());
                }
            }
        }
        let select = is_summary.then_some(Select(select));
        let found = if matches!(self.entity, EntityConfig::Collection(_)) {
            if let Some(id) = self.id {
                filters.push(field("parent").equals(id.clone()));
            }
            let mut find = FindVersions::new(slug)
                .depth(search.depth)
                .filter(Where::all_of(filters));
            (find.limit, find.page, find.sort) = (search.limit, search.page, sort);
            find.select = select;
            operations.versions.find_versions(req, find).await
        } else {
            let mut find = FindGlobalVersions::new(slug)
                .depth(search.depth)
                .filter(Where::all_of(filters));
            (find.limit, find.page, find.sort) = (search.limit, search.page, sort);
            find.select = select;
            operations.globals.find_global_versions(req, find).await
        };
        found
            .inspect_err(|error| error!("the versions of {slug} could not be read: {error}"))
            .ok()
    }

    async fn first(&self, filters: Vec<Where>, all: bool) -> Option<Value> {
        let search = Search {
            filters,
            depth: 0,
            limit: Some(1),
            page: None,
            sort: Some("-updatedAt"),
        };
        let found = self.search(search, all).await?;
        found.docs.first().map(summary)
    }

    async fn latest(&self, status: &str, all: bool) -> Option<Value> {
        let with_drafts = has_drafts(self.entity);
        let is_wanted = if status == "published" {
            self.has_published
        } else {
            with_drafts
        };
        if !is_wanted {
            return None;
        }
        let filter = with_drafts.then(|| field("version._status").equals(status));
        self.first(filter.into_iter().collect(), all).await
    }

    async fn version(&self, id: &str) -> Option<Document> {
        let req = self.in_locale(true);
        let operations = &self.req.cms.operations;
        let slug = self.entity.slug();
        let found = if matches!(self.entity, EntityConfig::Collection(_)) {
            let find = FindVersionById::new(slug, id).depth(1);
            operations.versions.find_version_by_id(req, find).await
        } else {
            let find = FindGlobalVersionById::new(slug, id).depth(1);
            operations
                .globals
                .find_global_version_by_id(req, find)
                .await
        };
        found.unwrap_or_else(|error| {
            error!("the version {id} of {slug} could not be read: {error}");
            None
        })
    }

    pub(super) async fn list(&self, params: &Document, in_drawer: bool) -> Option<Node> {
        let pagination = collection(self.entity).map(|own| own.admin.pagination.default_limit);
        let limit = number(params.get("limit")).unwrap_or(pagination.unwrap_or(10));
        let sort = params.get("sort").and_then(Value::as_str);
        let sort = sort.filter(|sort| !sort.is_empty());
        let search = Search {
            filters: Vec::new(),
            depth: 0,
            limit: Some(limit),
            page: number(params.get("page")),
            sort,
        };
        let (found, (published, draft)) = both(
            self.search(search, false),
            both(self.latest("published", false), self.latest("draft", false)),
        )
        .await;
        let found = found?;
        let mut data = json!(found);
        data["docs"] = found.docs.iter().map(summary).collect();
        let props = component::props([
            ("currentlyPublishedVersion", json!(published).into()),
            ("data", data.into()),
            ("inDrawer", json!(in_drawer.then_some(true)).into()),
            ("latestDraftVersion", json!(draft).into()),
            ("limit", limit.into()),
            ("sort", json!(sort).into()),
        ]);
        Some(panel("VersionsView").props(props).into())
    }

    async fn locales(&self, params: &Document) -> Result<Vec<String>> {
        let config = &self.req.cms.config;
        let Some(localization) = &config.localization else {
            return Ok(Vec::new());
        };
        let chosen = params.get("localeCodes").and_then(Value::as_str);
        let chosen = chosen.and_then(|codes| serde_json::from_str::<Vec<String>>(codes).ok());
        let mut locales = match chosen {
            Some(codes) => {
                let codes = codes.iter();
                codes
                    .filter_map(|code| localization.locale(code).cloned())
                    .collect()
            }
            None => localization.locales.clone(),
        };
        if let Some(filter) = &localization.filter_available_locales {
            let req = self.req.clone();
            locales = filter.call(FilterLocalesArgs { locales, req }).await?;
        }
        Ok(locales.into_iter().map(|locale| locale.code).collect())
    }

    pub(super) async fn compare(&self, params: &Document, id: &str) -> Result<Option<Node>> {
        let Some(to) = self.version(id).await else {
            return Ok(None);
        };
        let updated = to.get("updatedAt").cloned().unwrap_or_default();
        let is_older = || field("updatedAt").less_than(updated.clone());
        let is_published = field("version._status").equals("published");
        let chosen = params.get("versionFrom").and_then(Value::as_str);
        let chosen = chosen.filter(|id| !id.is_empty());
        let (previous, previous_published) = both(self.first(vec![is_older()], true), async {
            if has_drafts(self.entity) {
                self.first(vec![is_older(), is_published], true).await
            } else {
                None
            }
        })
        .await;
        let from = async {
            let chosen = match chosen {
                Some(id) => self.version(id).await,
                None => None,
            };
            if chosen.is_some() {
                return chosen;
            }
            let previous = previous.as_ref()?.get("id")?;
            self.version(&cargohold_fields::js::to_text(previous)).await
        };
        let (from, (published, draft)) = both(
            from,
            both(self.latest("published", false), self.latest("draft", true)),
        )
        .await;
        let config = &self.req.cms.config;
        let mut diffs = Props::new();
        custom_diffs(config, self.entity.fields(), &Paths::root(""), &mut diffs);
        let diffs = (!diffs.is_empty()).then(|| Node::object(diffs));
        let props = component::props([
            ("currentlyPublishedVersion", json!(published).into()),
            ("customDiffs", diffs.unwrap_or_default()),
            ("latestDraftVersion", json!(draft).into()),
            ("previousPublishedVersion", json!(previous_published).into()),
            ("previousVersion", json!(previous).into()),
            ("selectedLocales", json!(self.locales(params).await?).into()),
            ("versionFrom", json!(from).into()),
            ("versionTo", to.into()),
        ]);
        Ok(Some(panel("VersionView").props(props).into()))
    }
}

fn diff_of(field: &Field) -> Node {
    let standard = editor(field).and_then(|editor| editor.diff);
    let standard = standard.map(|diff| component::node(&diff, &Props::new()));
    let standard = standard.unwrap_or_default();
    match &field.admin.components.diff {
        Some(own) => component::node_or(own, &Props::new(), standard),
        None => standard,
    }
}

fn custom_diffs(config: &SanitizedConfig, fields: &[Field], parent: &Paths, diffs: &mut Props) {
    for (index, field) in fields.iter().enumerate() {
        let own = parent.of(field, index);
        let diff = diff_of(field);
        if !component::is_empty(&diff) {
            diffs.insert(own.schema.clone(), diff);
        }
        if let FieldKind::Blocks(kind) = &field.kind {
            for block in &kind.blocks {
                let (slug, fields) = match block {
                    BlockRef::Block(block) => (block.slug.as_str(), &block.fields),
                    BlockRef::Slug(slug) => match config.block(slug) {
                        Some(block) => (slug.as_str(), &block.block.fields),
                        None => continue,
                    },
                };
                custom_diffs(config, fields, &own.row(0, Some(slug)), diffs);
            }
        }
        custom_diffs(config, field.fields(), &own, diffs);
    }
}
