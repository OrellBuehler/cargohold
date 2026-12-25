mod filter_options;
mod groups;
mod hierarchy;

pub(crate) use hierarchy::plural;

use std::sync::Arc;

use cargohold_contracts::{
    BaseFilterArgs, ColumnPreference, Document, Element, EntityConfig, Error, FallbackLocale,
    FieldKind, Find, FindById, FlattenedField, Id, Node, Page, PageInfo, RenderList,
    RenderListResult, Req, Result, SanitizedCollection, Select, Sort, Toggle, Value,
    VisibleEntities, Where, document, field, json,
};
use cargohold_fields::js::to_number;
use tracing::error;

use crate::{
    client_config::static_label,
    columns::{self, Allowed},
    component::{self, Props, panel, ui},
    context::Context,
    document::{
        permissions::{is_permitted, permissions},
        slots::menu_items,
    },
    entity::has_drafts,
    page::visible_entities,
    preferences,
    route::parse_id,
    table::{self, Links, TableArgs},
    thumbnail, url, version_status,
};

const QUERY_PRESETS: &str = "payload-query-presets";

pub(crate) struct ListPage<'a> {
    pub(crate) context: &'a Context,
    pub(crate) collection: Arc<SanitizedCollection>,
    pub(crate) visible: &'a VisibleEntities,
    pub(crate) view_type: &'a str,
    pub(crate) query: Document,
    pub(crate) search_params: &'a Document,
    pub(crate) options: RenderList,
}

struct ListQuery {
    base_filter: Option<Where>,
    columns: Option<Vec<ColumnPreference>>,
    limit: i64,
    page: i64,
    preferences: Document,
    preset: Option<Document>,
    preset_permissions: Option<Value>,
    query: Document,
    sort: Option<String>,
}

pub(super) struct Rows<'a> {
    pub(super) req: &'a Req,
    pub(super) collection: &'a Arc<SanitizedCollection>,
    pub(super) columns: &'a [ColumnPreference],
    pub(super) allowed: Allowed<'a>,
    pub(super) filter: Where,
    pub(super) hierarchy_parent: Option<&'a str>,
    pub(super) is_trash: bool,
    pub(super) limit: i64,
    pub(super) page: i64,
    pub(super) select: Select,
    pub(super) sort: Option<Sort>,
    pub(super) view_type: &'a str,
    pub(super) with_thumbnail: bool,
}

pub(super) fn number(value: Option<&Value>) -> Option<i64> {
    let value = value.filter(|value| match value {
        Value::Number(_) => true,
        Value::String(text) => !text.trim().is_empty(),
        _ => false,
    })?;
    let number = to_number(value);
    number.is_finite().then_some(number as i64)
}

pub(super) fn text<'a>(document: &'a Document, key: &str) -> Option<&'a str> {
    let text = document.get(key)?.as_str()?;
    Some(text).filter(|text| !text.is_empty())
}

pub(super) fn combine(filters: impl IntoIterator<Item = Option<Where>>) -> Where {
    let filters = filters.into_iter().flatten();
    let filters: Vec<Where> = filters.filter(|filter| !filter.is_empty()).collect();
    if filters.is_empty() {
        return Where::default();
    }
    Where::all_of(filters)
}

pub(crate) fn search(collection: &SanitizedCollection, search: Option<&str>) -> Option<Where> {
    let admin = &collection.admin;
    let title = admin.use_as_title.clone().unwrap_or_else(|| "id".into());
    let title = [title];
    let fields = match admin.list_searchable_fields.as_slice() {
        [] => &title,
        fields => fields,
    };
    let search = search?;
    let is_word = to_number(&search.into()).is_nan();
    let fields = fields
        .iter()
        .filter(|name| !(is_word && is_number(&collection.flattened_fields, name)));
    let filters: Vec<_> = fields.map(|name| field(name).like(search)).collect();
    if filters.is_empty() {
        return Some(field("id").exists(false));
    }
    Some(Where::any_of(filters))
}

fn is_number(fields: &[FlattenedField], path: &str) -> bool {
    let (name, rest) = path.split_once('.').unwrap_or((path, ""));
    let found = fields.iter().find(|field| field.name() == Some(name));
    found.is_some_and(|field| match rest {
        "" => matches!(field.kind, FieldKind::Number(_)),
        rest => is_number(&field.fields, rest),
    })
}

impl Rows<'_> {
    pub(super) fn links(&self) -> Links<'_> {
        Links {
            req: self.req,
            collection: self.collection,
            hierarchy_parent: self.hierarchy_parent,
            view_type: Some(self.view_type),
        }
    }

    pub(super) fn table<'a>(&'a self, docs: &'a [Document]) -> TableArgs<'a> {
        TableArgs {
            fields: &self.collection.fields,
            allowed: self.allowed,
            columns: self.columns,
            docs,
            links: Some(self.links()),
        }
    }

    pub(super) async fn find(
        &self,
        filter: Where,
        limit: Option<i64>,
        page: Option<i64>,
    ) -> Result<Page> {
        let mut find = Find::new(self.collection.slug.as_str())
            .depth(i64::from(self.with_thumbnail))
            .draft(true)
            .include_lock_status(true)
            .select(self.select.clone())
            .trash(self.is_trash)
            .filter(filter);
        find.limit = limit.filter(|limit| *limit != 0);
        find.page = page.filter(|page| *page != 0);
        find.sort.clone_from(&self.sort);
        if self.with_thumbnail {
            find.populate = thumbnail::populate(self.req, self.collection);
        }
        self.req
            .cms
            .operations
            .read
            .find(self.req.clone(), find)
            .await
    }
}

impl ListPage<'_> {
    async fn preset(&self, id: Option<&Value>) -> (Option<Document>, Option<Value>) {
        let req = &self.context.req;
        let general = self.context.permissions.collections.get(QUERY_PRESETS);
        let general = general.map(|permissions| json!(permissions));
        let presets = req.cms.config.collection(QUERY_PRESETS);
        let id = id.filter(|id| !id.is_null()).and_then(Id::from_value);
        let (Some(presets), Some(id)) = (presets, id) else {
            return (None, general);
        };
        let find = FindById::new(QUERY_PRESETS, id.clone()).depth(0);
        let found = req.cms.operations.read.find_by_id(req.clone(), find).await;
        let preset = found.unwrap_or_else(|error| {
            error!("Error fetching query preset or preset permissions: {error}");
            None
        });
        let Some(preset) = preset else {
            return (None, general);
        };
        let entity = EntityConfig::Collection(presets.clone());
        let own = permissions(req, &entity, Some(&id), Some(&preset)).await;
        (Some(preset), json!(own.document).into())
    }

    async fn query(&mut self) -> Result<ListQuery> {
        let req = &self.context.req;
        let collection = &self.collection;
        let mut query = std::mem::take(&mut self.query);
        if let Some(Value::String(by_group)) = query.get("queryByGroup") {
            let parsed = serde_json::from_str(by_group).unwrap_or_default();
            query.insert("queryByGroup".into(), parsed);
        }
        let mut changes = Document::new();
        if let Some(columns) = columns::from_query(query.get("columns")) {
            changes.insert("columns".into(), json!(columns));
        }
        for key in ["groupBy", "preset", "sort"] {
            if let Some(value) = query.get(key) {
                changes.insert(key.into(), value.clone());
            }
        }
        if let Some(limit) = number(query.get("limit")) {
            changes.insert("limit".into(), limit.into());
        }
        let key = format!("collection-{}", collection.slug);
        let stored = preferences::merge(req, &key, changes.into()).await?;
        let stored = stored.as_object().cloned().unwrap_or_default();

        let (preset, preset_permissions) = self.preset(stored.get("preset")).await;
        match preset.as_ref().and_then(|preset| preset.get("id")) {
            Some(id) => query.insert("preset".into(), id.clone()),
            None => query.shift_remove("preset"),
        };
        let of_preset = |key: &str| {
            let value = preset.as_ref()?.get(key)?;
            Some(value.clone()).filter(|value| !value.is_null())
        };
        if query.get("where").is_none_or(Value::is_null) {
            query.shift_remove("where");
            if let Some(filter) = of_preset("where") {
                query.insert("where".into(), filter);
            }
        }
        if query.get("groupBy").is_none_or(Value::is_null) {
            query.shift_remove("groupBy");
            if let Some(group_by) = of_preset("groupBy").or_else(|| stored.get("groupBy").cloned())
            {
                query.insert("groupBy".into(), group_by);
            }
        }
        let preferred = columns::from_query(query.get("columns"))
            .or_else(|| columns::from_query(of_preset("columns").as_ref()))
            .or_else(|| columns::from_query(stored.get("columns")));
        match &preferred {
            Some(columns) => query.insert("columns".into(), columns::to_query(columns)),
            None => query.shift_remove("columns"),
        };
        let page = number(query.get("page")).unwrap_or(0);
        query.insert("page".into(), page.into());
        let limit = number(stored.get("limit")).filter(|limit| *limit != 0);
        let limit = limit.unwrap_or(collection.admin.pagination.default_limit);
        query.insert("limit".into(), limit.into());
        let default_sort = collection.default_sort.as_ref();
        let default_sort = default_sort.map(|sort| sort.0.join(","));
        let sort = text(&stored, "sort").map(str::to_owned).or(default_sort);
        match &sort {
            Some(sort) => query.insert("sort".into(), sort.as_str().into()),
            None => query.shift_remove("sort"),
        };
        let admin = &collection.admin;
        let base = admin
            .base_filter
            .as_ref()
            .or(admin.base_list_filter.as_ref());
        let base_filter = match base {
            Some(base) => {
                let args = BaseFilterArgs {
                    req: req.clone(),
                    limit,
                    page,
                    sort: sort.clone(),
                };
                base.call(args).await?
            }
            None => None,
        };
        Ok(ListQuery {
            base_filter,
            columns: preferred,
            limit,
            page,
            preferences: stored,
            preset,
            preset_permissions,
            query,
            sort,
        })
    }

    fn is_visible(&self) -> bool {
        let slug = &self.collection.slug;
        let permissions = self.context.permissions.collections.get(slug);
        permissions.is_some_and(|permissions| is_permitted(&permissions.read))
            && (self.visible.collections.contains(slug) || self.options.override_entity_visibility)
    }

    fn select(&self, columns: &[ColumnPreference], layout: &str) -> (Select, bool) {
        let collection = &self.collection;
        let mut select = columns::to_select(columns);
        thumbnail::add_upload_fields(collection, &mut select);
        let mut add = |name: &str| {
            select.insert(name.into(), true.into());
        };
        if let Some(title) = &collection.admin.use_as_title {
            add(title);
        }
        add("updatedAt");
        if let Some(hierarchy) = collection.hierarchy.get()
            && let Some(specific) = hierarchy.collection_specific.get()
            && let Some(name) = &specific.field_name
        {
            add(name);
        }
        let is_grid = layout == "grid" && self.view_type != "hierarchy";
        let thumbnail = collection.admin.use_as_thumbnail.as_deref();
        let thumbnail = thumbnail.filter(|_| is_grid);
        if let Some(name) = thumbnail {
            add(name);
        }
        if collection.orderable {
            add("_order");
        }
        if has_drafts(&EntityConfig::Collection(collection.clone())) {
            add("_status");
        }
        columns::add_timezones(&collection.flattened_fields, &mut select);
        (Select(select), thumbnail.is_some())
    }

    async fn slots(&self, shared: &Props) -> Props {
        let req = &self.context.req;
        let collection = &self.collection;
        let own = |key: &str| collection.admin.components.get(key);
        let mut slots = Props::new();
        let mut set = |name: &str, node: Node| {
            if !component::is_empty(&node) {
                slots.insert(name.into(), node);
            }
        };
        set("AfterList", component::render(own("afterList"), shared));
        let entity = EntityConfig::Collection(collection.clone());
        let items = own("listMenuItems");
        let items = menu_items(req, &entity, items, &self.context.permissions).await;
        if !items.is_empty() {
            let items = component::nodes(&items, shared);
            set("listMenuItems", [items].into_iter().collect());
        }
        set(
            "AfterListTable",
            component::render(own("afterListTable"), shared),
        );
        set("BeforeList", component::render(own("beforeList"), shared));
        let before_table = component::render(own("beforeListTable"), shared);
        let missing = self.search_params.get("notFound").and_then(Value::as_str);
        match missing.filter(|id| !id.is_empty()) {
            Some(id) => {
                let text = req.t_with("error:documentNotFound", &document! { "id": id });
                let banner = ui("Banner")
                    .prop("className", "list-view__not-found-banner")
                    .prop("type", "danger")
                    .prop("children", text);
                let children = [banner.into(), before_table];
                let children = children
                    .into_iter()
                    .filter(|node| !component::is_empty(node));
                set(
                    "BeforeListTable",
                    Element::new("Fragment").children(children).into(),
                );
            }
            None => set("BeforeListTable", before_table),
        }
        let description = collection.admin.description.as_ref();
        let description = description.map(|label| static_label(label, &req.i18n));
        let props = component::props([
            ("collectionSlug", collection.slug.as_str().into()),
            ("description", json!(description).into()),
        ]);
        set("Description", component::render(own("Description"), &props));
        let no_results = own("views").and_then(|views| views.get("list")?.get("NoResults"));
        set("NoResults", component::render(no_results, shared));
        slots
    }

    pub(crate) async fn render(mut self) -> Result<Option<Node>> {
        if !self.is_visible() {
            return Ok(None);
        }
        let query = self.query().await?;
        let context = self.context;
        let req = &context.req;
        let collection = self.collection.clone();
        let slug = collection.slug.as_str();
        let search_text = text(&query.query, "search").map(str::to_owned);
        let search_text = search_text.as_deref();
        let own_filter = query.query.get("where").cloned().map(Where::from);
        let is_trash = self.view_type == "trash";
        let filter = combine([own_filter, query.base_filter.clone()]);
        let mut filter = match search(&collection, search_text) {
            Some(search) => filter.and(search),
            None => filter,
        };
        if is_trash {
            filter = Where::all_of([filter, field("deletedAt").exists(true)]);
        }

        let own_permissions = context.permissions.collections.get(slug);
        let fields = own_permissions.and_then(|own| own.fields.as_ref());
        let fields = fields.map(|fields| json!(fields));
        let allowed = Allowed::of(fields.as_ref());
        let columns = columns::of_collection(&collection, allowed, query.columns.clone());
        let layout = text(&query.preferences, "documentLayout")
            .filter(|layout| ["grid", "table"].contains(layout))
            .or(collection.admin.default_document_layout.as_deref())
            .unwrap_or(if collection.upload.is_enabled() {
                "grid"
            } else {
                "table"
            });
        let (select, with_thumbnail) = self.select(&columns, layout);

        let in_drawer = self.options.drawer_slug.is_some();
        let hierarchy = collection.hierarchy.get();
        let parent_name =
            hierarchy.map(|hierarchy| hierarchy.parent_field_name.as_deref().unwrap_or("parent"));
        let parent_id = parent_name
            .and_then(|name| text(self.search_params, name))
            .filter(|id| *id != "null")
            .map(|id| parse_id(req, None, id));
        let current = match (&parent_id, hierarchy) {
            (Some(id), Some(_)) => hierarchy::current(req, &collection, id).await,
            _ => None,
        };

        let rows = Rows {
            req,
            collection: &collection,
            columns: &columns,
            allowed,
            filter,
            hierarchy_parent: parent_name.filter(|_| !in_drawer && self.view_type == "list"),
            is_trash,
            limit: query.limit,
            page: query.page,
            select,
            sort: query.sort.as_deref().map(Sort::from),
            view_type: self.view_type,
            with_thumbnail,
        };
        let mut data = json!(Page::<Document> {
            docs: Vec::new(),
            info: PageInfo {
                limit: query.limit,
                paging_counter: 0,
                ..PageInfo::new(0, 0, 1)
            },
        });
        let mut parts = Props::new();
        let mut docs = Vec::new();
        let found = match text(&query.query, "groupBy") {
            Some(group_by) => {
                let by_group = query.query.get("queryByGroup");
                groups::find(&rows, group_by, by_group).await.map(|found| {
                    docs = found.docs;
                    data = found.data;
                    parts = found.parts;
                })
            }
            None => self.rows(&rows).await.map(|(page, table)| {
                docs.clone_from(&page.docs);
                data = json!(page);
                parts.extend(table);
            }),
        };
        if let Err(error) = found
            && error.name != "QueryError"
        {
            error!("the list of {slug} could not be read: {error}");
            return Err(error);
        }

        let entity = EntityConfig::Collection(collection.clone());
        let empty = Document::new();
        let own = permissions(req, &entity, None, Some(&empty)).await;
        let create_url = url::admin(&req.cms.config, &format!("/collections/{slug}/create"));
        let has_create = own_permissions.is_some_and(|own| is_permitted(&own.create));
        let mut shared = Props::from([
            ("collectionSlug".into(), slug.into()),
            ("hasDeletePermission".into(), own.can_delete.into()),
            ("hasTrashPermission".into(), own.can_trash.into()),
            ("newDocumentURL".into(), create_url.into()),
            ("viewType".into(), self.view_type.into()),
        ]);
        if has_create {
            shared.insert("hasCreatePermission".into(), true.into());
        }
        let mut all = self.slots(&shared).await;
        shared.shift_remove("newDocumentURL");
        shared.shift_remove("hasCreatePermission");

        let options = &self.options;
        all.extend(shared);
        all.extend(parts);
        let mut view = panel("ListView")
            .props(all)
            .prop("documentLayout", layout)
            .prop("enableRowSelections", options.enable_row_selections)
            .prop("renderedFilters", table::filters(&collection))
            .prop(
                "resolvedFilterOptions",
                filter_options::resolve(req, &collection).await?,
            )
            .prop("preferences", query.preferences)
            .prop("query", query.query);
        let flags = [
            (
                "disableBulkDelete",
                collection.disable_bulk_delete || options.disable_bulk_delete,
            ),
            (
                "disableBulkEdit",
                collection.disable_bulk_edit || options.disable_bulk_edit,
            ),
            ("disableQueryPresets", options.disable_query_presets),
        ];
        for (name, is_disabled) in flags {
            if is_disabled {
                view = view.prop(name, true);
            }
        }
        if let Some(filter) = &query.base_filter {
            view = view.prop("baseFilter", json!(filter));
        }
        if let Some(preset) = query.preset {
            view = view.prop("queryPreset", preset);
        }
        if let Some(permissions) = query.preset_permissions {
            view = view.prop("queryPresetPermissions", permissions);
        }
        if let Some(current) = current {
            view = view.prop("currentHierarchyItem", current);
        }
        if in_drawer {
            view = view.prop("isInDrawer", true);
        }
        let is_hierarchy = self.view_type == "hierarchy";
        if !in_drawer
            && !is_hierarchy
            && let Some(urls) = rows.links().custom(&docs).await?
        {
            view = view.prop("documentURLs", json!(urls));
        }
        let views = collection.admin.components.get("views");
        let custom = views.and_then(|views| views.get("list")?.get("Component"));
        if let Some(custom) = component::reference(custom) {
            view = view.prop("Component", custom);
        }
        if let (true, Toggle::Enabled(settings)) = (is_hierarchy, &collection.hierarchy) {
            let args = hierarchy::Args {
                context,
                collection: &collection,
                settings,
                base_filter: query.base_filter.as_ref(),
                parent_id,
                search: search_text,
                type_filter: text(self.search_params, "typeFilter"),
            };
            let found = hierarchy::find(args).await?;
            data = found.children;
            view = view
                .prop("hierarchyData", found.data)
                .prop("hierarchy", found.provider);
        }
        Ok(Some(view.prop("data", data).into()))
    }

    async fn rows(&self, rows: &Rows<'_>) -> Result<(Page, Props)> {
        let mut page = rows
            .find(rows.filter.clone(), Some(rows.limit), Some(rows.page))
            .await?;
        version_status::add(rows.req, rows.collection, &mut page.docs).await;
        let table = table::table(rows.table(&page.docs)).await?;
        Ok((page, table::props(table)))
    }
}

pub(crate) async fn render_list(context: &Context, args: RenderList) -> Result<RenderListResult> {
    let context = Context {
        req: context
            .req
            .with(|parts| parts.fallback_locale = Some(FallbackLocale::Disabled)),
        user: context.user.clone(),
        permissions: context.permissions.clone(),
    };
    let req = &context.req;
    if req.user.is_none() {
        return Err(Error::unauthorized(&req.i18n));
    }
    let slug = args.collection_slug.clone();
    let collection = req.cms.config.collection(&slug);
    let collection = collection
        .ok_or_else(|| Error::not_found(&req.i18n))?
        .clone();
    let stored = preferences::get(req, &format!("collection-{slug}")).await?;
    let Value::Object(query) = json!(args.query) else {
        return Err(Error::internal("a query is an object"));
    };
    let page = ListPage {
        context: &context,
        collection,
        visible: &visible_entities(req),
        view_type: "list",
        query,
        search_params: &Document::new(),
        options: args,
    };
    let list = page.render().await?;
    Ok(RenderListResult {
        list: list
            .ok_or_else(|| Error::api("not-found", http::StatusCode::INTERNAL_SERVER_ERROR))?,
        preferences: stored.and_then(|stored| stored.as_object().cloned()),
    })
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Collection, CollectionAdmin, json, number, text};

    use super::search;

    #[test]
    fn a_word_is_not_searched_in_numbers() {
        let admin = CollectionAdmin::new();
        let posts = Collection::new("posts")
            .admin(admin.list_searchable_fields(["title", "number"]))
            .field(text("title"))
            .field(number("number"));
        let filter = |text| json!(search(&posts.clone().into(), Some(text)));
        assert_eq!(
            filter("one"),
            json!({ "or": [{ "title": { "like": "one" } }] })
        );
        let both = json!([{ "title": { "like": "7" } }, { "number": { "like": "7" } }]);
        assert_eq!(filter("7"), json!({ "or": both }));

        let admin = CollectionAdmin::new().use_as_title("number");
        let counts = Collection::new("counts")
            .admin(admin)
            .field(number("number"));
        let filter = json!(search(&counts.into(), Some("one")));
        assert_eq!(filter, json!({ "id": { "exists": false } }));
    }
}
