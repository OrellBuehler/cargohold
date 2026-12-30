use async_trait::async_trait;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, Serializer, ser::Error as _};

use crate::{
    CollectionPermissions, Document, Error, File, Id, Page, Permissions, Req, Result, Select, Sort,
    User, Value, Where, WidgetWidth, json, macros::model, present,
};

pub type FormState = IndexMap<String, FieldState>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Node(Value);

impl Node {
    pub fn reference(component: &str) -> Self {
        Self(json!({ "$reference": component }))
    }

    pub fn object<K: Into<String>, N: Into<Self>>(
        entries: impl IntoIterator<Item = (K, N)>,
    ) -> Self {
        let entries = entries.into_iter();
        Self(
            entries
                .map(|(key, node)| (escape_key(key.into()), node.into().0))
                .collect(),
        )
    }

    pub fn map<K: Into<String>, N: Into<Self>>(entries: impl IntoIterator<Item = (K, N)>) -> Self {
        Self(json!({ "$map": Self::object(entries) }))
    }

    pub fn config(value: Value) -> Self {
        Self(escape_unless(is_component, value))
    }

    pub fn as_value(&self) -> &Value {
        &self.0
    }

    pub fn add_props(&mut self, props_of: &mut impl FnMut(&str) -> Option<IndexMap<String, Self>>) {
        add_props(&mut self.0, props_of);
    }
}

fn add_props(value: &mut Value, props_of: &mut impl FnMut(&str) -> Option<IndexMap<String, Node>>) {
    match value {
        Value::Array(items) => {
            for item in items {
                add_props(item, props_of);
            }
        }
        Value::Object(object) => {
            let component = object.get("$component").and_then(Value::as_str);
            if let Some(added) = component.and_then(&mut *props_of) {
                let props = object.entry("props").or_insert_with(|| json!({}));
                if let Value::Object(props) = props {
                    props.extend(added.into_iter().map(|(name, node)| (name, node.0)));
                }
            }
            for value in object.values_mut() {
                add_props(value, props_of);
            }
        }
        _ => {}
    }
}

impl<T: Into<Value>> From<T> for Node {
    fn from(value: T) -> Self {
        Self(escape(value.into()))
    }
}

impl<N: Into<Node>> FromIterator<N> for Node {
    fn from_iter<I: IntoIterator<Item = N>>(nodes: I) -> Self {
        Self(nodes.into_iter().map(|node| node.into().0).collect())
    }
}

macro_rules! nodes {
    ($($answer:ty),* $(,)?) => {
        $(impl From<$answer> for Node {
            fn from(answer: $answer) -> Self {
                Self(json!(answer))
            }
        })*
    };
}

nodes!(Element, FieldState, Table);

fn escape_key(key: String) -> String {
    if key.starts_with('$') {
        format!("${key}")
    } else {
        key
    }
}

fn escape_unless(is_kept: fn(&Document) -> bool, value: Value) -> Value {
    match value {
        Value::Array(items) => {
            let items = items.into_iter();
            items.map(|item| escape_unless(is_kept, item)).collect()
        }
        Value::Object(object) if !is_kept(&object) => object
            .into_iter()
            .map(|(key, value)| (escape_key(key), escape_unless(is_kept, value)))
            .collect(),
        value => value,
    }
}

fn is_component(object: &Document) -> bool {
    object.contains_key("$component") || object.contains_key("$reference")
}

fn escape(value: Value) -> Value {
    escape_unless(|_| false, value)
}

fn data<T: Serialize, S: Serializer>(
    value: &T,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    escape(serde_json::to_value(value).map_err(S::Error::custom)?).serialize(serializer)
}

fn config<T: Serialize, S: Serializer>(
    value: &T,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    let value = serde_json::to_value(value).map_err(S::Error::custom)?;
    escape_unless(is_component, value).serialize(serializer)
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Element(#[serde(rename = "$component")] component: String) {
        key: Option<String>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        props: IndexMap<String, Node>,
        fallback: Option<Node>,
    }
}

impl Element {
    pub fn prop(mut self, name: &str, value: impl Into<Node>) -> Self {
        self.props.insert(name.into(), value.into());
        self
    }

    pub fn children<N: Into<Node>>(self, children: impl IntoIterator<Item = N>) -> Self {
        self.prop("children", children.into_iter().collect::<Node>())
    }
}

#[async_trait]
pub trait Panel: Send + Sync {
    fn file(&self, path: &str) -> Option<File>;
    async fn layout(&self, req: Req) -> Result<Layout>;
    async fn page(&self, req: Req, args: PageArgs) -> Result<PageAnswer>;
    async fn call(&self, req: Req, call: ServerFunction) -> Result<Value>;
}

#[async_trait]
impl Panel for crate::NotImplemented {
    fn file(&self, _path: &str) -> Option<File> {
        None
    }

    async fn layout(&self, _req: Req) -> Result<Layout> {
        Err(Error::not_implemented("the panel's layout"))
    }

    async fn page(&self, _req: Req, _args: PageArgs) -> Result<PageAnswer> {
        Err(Error::not_implemented("the panel's page"))
    }

    async fn call(&self, _req: Req, _call: ServerFunction) -> Result<Value> {
        Err(Error::not_implemented("the panel's server function"))
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Boot {
        base_path: String,
        layout: Option<Layout>,
        page: Option<PageAnswer>,
        routes: BootRoutes,
        trailing_slash: bool,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootRoutes {
    pub admin: String,
    pub api: String,
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Layout {
        #[serde(serialize_with = "config")]
        client_config: Value,
        #[serde(rename = "dateFNSKey")]
        date_fns_key: String,
        dir: Direction,
        fallback_lang: String,
        high_contrast_mode: bool,
        high_contrast_mode_source: PreferenceSource,
        is_embedded: bool,
        is_nav_open: bool,
        language_code: String,
        language_options: Vec<LanguageOption>,
        locale: Option<String>,
        permissions: Option<Permissions>,
        providers: Option<Node>,
        should_show_help_tooltips: bool,
        suppress_hydration_warning: bool,
        theme: String,
        theme_source: PreferenceSource,
        #[serde(skip_serializing_if = "Document::is_empty")]
        translations: Document,
        #[serde(serialize_with = "data")]
        user: Option<User>,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreferenceSource {
    Config,
    Cookies,
    #[default]
    Fallback,
    Headers,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageOption {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PageArgs {
    pub segments: Vec<String>,
    pub search_params: Document,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PageAnswer {
    Redirect { url: String },
    View(Box<PageView>),
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct PageView(view: Node, view_type: String) {
        #[serde(serialize_with = "config")]
        client_config: Value,
        collection_icons: Option<Node>,
        collection_slug: Option<String>,
        document_sub_view_type: Option<String>,
        global_slug: Option<String>,
        locale: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        meta: Document,
        not_found: bool,
        permissions: Permissions,
        #[serde(skip_serializing_if = "Document::is_empty")]
        route_params: Document,
        template_class_name: Option<String>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        template_props: IndexMap<String, Node>,
        template_type: Option<TemplateType>,
        #[serde(serialize_with = "data")]
        user: Option<User>,
        view_actions: Vec<Node>,
        visible_entities: VisibleEntities,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TemplateType {
    Default,
    Minimal,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibleEntities {
    pub collections: Vec<String>,
    pub globals: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServerFunctionCall {
    #[serde(flatten)]
    pub function: ServerFunction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "name", content = "args", rename_all = "kebab-case")]
pub enum ServerFunction {
    CopyDataFromLocale(CopyDataFromLocale),
    FormState(Box<BuildFormState>),
    GetActivityWidgetDocs(GetActivityWidgetDocs),
    GetDefaultLayout(Document),
    GetUpcomingScheduledPublish(GetUpcomingScheduledPublish),
    RenderDocument(Box<RenderDocument>),
    RenderDocumentSlots(RenderDocumentSlots),
    RenderField(Box<RenderField>),
    RenderList(Box<RenderList>),
    RenderTab(RenderTab),
    RenderWidget(RenderWidget),
    SchedulePublish(SchedulePublishCall),
    Slugify(Box<SlugifyCall>),
    SwitchLanguage { lang: String },
    TableState(Box<BuildTableState>),
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct FieldState {
        active_tab: Option<Value>,
        added_by_server: Option<bool>,
        blocks_filter_options: Option<Vec<String>>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        custom_components: IndexMap<String, Node>,
        disable_form_data: Option<bool>,
        error_message: Option<String>,
        error_paths: Option<Vec<String>>,
        filter_options: Option<IndexMap<String, FilterOption>>,
        #[serde(serialize_with = "data", deserialize_with = "present")]
        initial_value: Option<Value>,
        last_rendered_path: Option<String>,
        passes_condition: Option<bool>,
        rows: Option<Vec<Row>>,
        select_filter_options: Option<Vec<Value>>,
        valid: Option<bool>,
        #[serde(serialize_with = "data", deserialize_with = "present")]
        value: Option<Value>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FilterOption {
    All(bool),
    Where(Where),
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Row(id: String) {
        added_by_server: Option<bool>,
        block_type: Option<String>,
        collapsed: Option<bool>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        custom_components: IndexMap<String, Node>,
        is_loading: Option<bool>,
        last_rendered_path: Option<String>,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct BuildFormState {
        check_for_stale_data: bool,
        collection_slug: Option<String>,
        data: Option<Document>,
        doc_permissions: Option<CollectionPermissions>,
        doc_preferences: Option<Document>,
        document_form_state: Option<FormState>,
        form_state: Option<FormState>,
        global_slug: Option<String>,
        id: Option<Id>,
        initial_block_data: Option<Document>,
        initial_block_form_state: Option<FormState>,
        locale: Option<String>,
        operation: Option<String>,
        original_updated_at: Option<String>,
        read_only: bool,
        render_all_fields: bool,
        #[serde(rename = "returnFrontendURL")]
        return_frontend_url: bool,
        #[serde(rename = "returnLivePreviewURL")]
        return_live_preview_url: bool,
        return_lock_status: bool,
        #[serde(rename = "returnPreviewURL")]
        return_preview_url: bool,
        schema_path: Option<String>,
        select: Option<Select>,
        skip_client_config_auth: bool,
        skip_validation: bool,
        update_last_edited: bool,
        widget_slug: Option<String>,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct FormStateResult(state: FormState) {
        #[serde(serialize_with = "config")]
        client_config: Option<Value>,
        #[serde(rename = "frontendURL")]
        frontend_url: Option<String>,
        index_path: Option<String>,
        #[serde(rename = "livePreviewURL")]
        live_preview_url: Option<String>,
        locked_state: Option<LockedState>,
        #[serde(rename = "previewURL")]
        preview_url: Option<String>,
        stale_data_state: Option<StaleDataState>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockedState {
    pub is_locked: bool,
    pub last_edited_at: String,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    pub user: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleDataState {
    pub current_updated_at: String,
    pub is_stale: bool,
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct ListQuery {
        columns: Option<Value>,
        group_by: Option<String>,
        limit: Option<i64>,
        page: Option<i64>,
        preset: Option<Id>,
        query_by_group: Option<IndexMap<String, Value>>,
        search: Option<String>,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Option<Where>,
        #[serde(flatten)]
        other: Document,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnPreference {
    pub accessor: String,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CollectionSlugs {
    One(String),
    Many(Vec<String>),
}

impl Default for CollectionSlugs {
    fn default() -> Self {
        Self::Many(Vec::new())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableParent {
    pub collection_slug: String,
    pub id: Id,
    pub join_path: String,
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct BuildTableState {
        collection_slug: CollectionSlugs,
        columns: Option<Vec<ColumnPreference>>,
        data: Option<Page>,
        enable_row_selections: bool,
        orderable_field_name: Option<String>,
        parent: Option<TableParent>,
        query: Option<ListQuery>,
        render_row_types: bool,
        table_appearance: Option<String>,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Table(columns: Vec<ColumnPreference>) {
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        custom_cell_props: IndexMap<String, Node>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        custom_cells: IndexMap<String, Node>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        custom_labels: IndexMap<String, Node>,
        #[serde(rename = "documentURLs", skip_serializing_if = "IndexMap::is_empty")]
        document_urls: IndexMap<String, Option<String>>,
        hierarchy_parent_field_name: Option<String>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStateResult {
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "config")]
    pub client_config: Option<Value>,
    #[serde(serialize_with = "data")]
    pub data: Page,
    #[serde(serialize_with = "data")]
    pub preferences: Option<Document>,
    pub rendered_filters: Node,
    pub table: Table,
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct RenderDocument(collection_slug: String) {
        disable_actions: bool,
        #[serde(rename = "docID")]
        doc_id: Option<Id>,
        drawer_slug: Option<String>,
        initial_data: Option<Document>,
        initial_state: Option<FormState>,
        override_entity_visibility: bool,
        params_override: Option<Document>,
        redirect_after_create: Option<bool>,
        redirect_after_delete: Option<bool>,
        redirect_after_duplicate: Option<bool>,
        redirect_after_restore: Option<bool>,
        search_params: Document,
        versions: Option<Document>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderDocumentResult {
    #[serde(serialize_with = "data")]
    pub data: Option<Document>,
    #[serde(rename = "Document")]
    pub document: Node,
    #[serde(serialize_with = "data")]
    pub preferences: Option<Document>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RenderDocumentSlots {
    pub collection_slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
}

pub type DocumentSlots = IndexMap<String, Node>;

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct RenderField(schema_path: String) {
        hidden: Option<bool>,
        #[serde(deserialize_with = "present")]
        initial_value: Option<Value>,
        #[serde(deserialize_with = "present")]
        label: Option<Value>,
        name: Option<String>,
        path: Option<String>,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct RenderList(collection_slug: String) {
        disable_actions: bool,
        disable_bulk_delete: bool,
        disable_bulk_edit: bool,
        disable_query_presets: bool,
        drawer_slug: Option<String>,
        enable_row_selections: bool,
        override_entity_visibility: bool,
        query: ListQuery,
        redirect_after_delete: Option<bool>,
        redirect_after_duplicate: Option<bool>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderListResult {
    #[serde(rename = "List")]
    pub list: Node,
    #[serde(serialize_with = "data")]
    pub preferences: Option<Document>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RenderTab {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_params: Option<Document>,
    pub tab_slug: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RenderWidget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widget_data: Option<Document>,
    pub widget_slug: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderedComponent {
    pub component: Node,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefaultLayoutResult {
    pub layout: Vec<RenderedWidget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderedWidget {
    pub component: Node,
    pub item: WidgetItem,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetItem {
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    pub data: Option<Document>,
    pub id: String,
    pub max_width: WidgetWidth,
    pub min_width: WidgetWidth,
    pub width: WidgetWidth,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GetActivityWidgetDocs {
    pub excluded_collections: Vec<String>,
    pub limit: i64,
    pub page: i64,
    pub should_include_pin_placeholder: bool,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDocs {
    #[serde(serialize_with = "data")]
    pub items: Vec<Document>,
    pub page: i64,
    pub total_docs: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GetUpcomingScheduledPublish {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct SchedulePublishCall {
        date: Option<String>,
        #[serde(rename = "deleteID")]
        delete_id: Option<Id>,
        doc: Option<Document>,
        global: Option<String>,
        locale_to_publish: Option<String>,
        timezone: Option<String>,
        #[serde(rename = "type")]
        kind: Option<String>,
    }
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct SlugifyCall {
        collection_slug: Option<String>,
        data: Option<Document>,
        global_slug: Option<String>,
        id: Option<Id>,
        locale: Option<String>,
        path: Option<String>,
        #[serde(deserialize_with = "present")]
        value_to_slugify: Option<Value>,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CopyDataFromLocale {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_slug: Option<String>,
    #[serde(rename = "docID", skip_serializing_if = "Option::is_none")]
    pub doc_id: Option<Id>,
    pub from_locale: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_slug: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub override_data: bool,
    pub to_locale: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document;

    #[test]
    fn components_are_named_by_package_and_export() {
        let label = Element::new("@payloadcms/ui#FieldLabel").prop("label", "Title");
        let state = FieldState {
            custom_components: IndexMap::from([("Label".into(), label.into())]),
            value: Some(Value::Null),
            ..FieldState::default()
        };
        assert_eq!(
            json!(state),
            json!({
                "customComponents": {
                    "Label": {
                        "$component": "@payloadcms/ui#FieldLabel",
                        "props": { "label": "Title" },
                    },
                },
                "value": null,
            })
        );
    }

    #[test]
    fn components_get_more_props() {
        let logo = || Element::new("/Logo#Logo");
        let stored = json!({ "$component": "/Logo#Logo" });
        let mut view: Node = Element::new("div")
            .prop("doc", stored)
            .children([logo(), logo().prop("size", 1)])
            .into();
        view.add_props(&mut |component| {
            let props = json!({ "$component": "a" });
            (component == "/Logo#Logo").then(|| IndexMap::from([("data".into(), props.into())]))
        });
        let data = json!({ "$$component": "a" });
        assert_eq!(
            view.as_value(),
            &json!({ "$component": "div", "props": {
                "doc": { "$$component": "/Logo#Logo" },
                "children": [
                    { "$component": "/Logo#Logo", "props": { "data": data } },
                    { "$component": "/Logo#Logo", "props": { "size": 1, "data": data } },
                ],
            } })
        );
    }

    #[test]
    fn data_never_becomes_a_component() {
        let stored = json!({ "$component": "a", "$$map": [{ "$reference": 1 }] });
        let sent = json!({ "$$component": "a", "$$$map": [{ "$$reference": 1 }] });
        let state = FieldState::default()
            .value(stored.clone())
            .initial_value(stored.clone());
        assert_eq!(json!(state), json!({ "initialValue": sent, "value": sent }));

        let element = Element::new("div")
            .prop("doc", stored.clone())
            .prop("icons", Node::map([("$a", Element::new("b"))]))
            .prop("state", Node::object([("json", state)]))
            .prop("type", Node::reference("/Logo#Logo"))
            .children([Node::from(stored), Element::new("i").into()]);
        assert_eq!(
            json!(element),
            json!({
                "$component": "div",
                "props": {
                    "children": [sent, { "$component": "i" }],
                    "doc": sent,
                    "icons": { "$map": { "$$a": { "$component": "b" } } },
                    "state": { "json": { "initialValue": sent, "value": sent } },
                    "type": { "$reference": "/Logo#Logo" },
                },
            })
        );
    }

    #[test]
    fn server_function_calls_parse() {
        let call: ServerFunctionCall = serde_json::from_value(json!({
            "name": "form-state",
            "args": {
                "collectionSlug": "posts",
                "docPermissions": { "fields": true },
                "operation": "create",
                "formState": { "title": { "value": "a", "initialValue": null } },
            },
            "locale": "en",
        }))
        .unwrap();
        let ServerFunction::FormState(args) = &call.function else {
            panic!("wrong function");
        };
        assert_eq!(args.collection_slug.as_deref(), Some("posts"));
        let title = &args.form_state.as_ref().unwrap()["title"];
        assert_eq!(title.value, Some(json!("a")));
        assert_eq!(title.initial_value, Some(Value::Null));
        assert_eq!(call.locale.as_deref(), Some("en"));

        let args = PageArgs {
            segments: vec!["collections".into()],
            search_params: document! { "page": "2" },
        };
        assert_eq!(
            json!(args),
            json!({ "segments": ["collections"], "searchParams": { "page": "2" } })
        );
    }
}
