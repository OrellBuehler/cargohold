use async_trait::async_trait;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{
    CollectionPermissions, Document, Error, Id, Page, Permissions, Req, Result, Select, Sort, User,
    Value, Where, WidgetWidth, macros::model, present,
};

pub type Node = Value;
pub type FormState = IndexMap<String, FieldState>;

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Element(#[serde(rename = "$component")] component: String) {
        key: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        props: Document,
    }
}

impl Element {
    pub fn prop(mut self, name: &str, value: impl Into<Node>) -> Self {
        self.props.insert(name.into(), value.into());
        self
    }

    pub fn children(self, children: impl IntoIterator<Item = impl Into<Node>>) -> Self {
        let children: Vec<Node> = children.into_iter().map(Into::into).collect();
        self.prop("children", children)
    }
}

impl From<Element> for Node {
    fn from(element: Element) -> Self {
        crate::json!(element)
    }
}

#[async_trait]
pub trait Panel: Send + Sync {
    async fn layout(&self, req: Req) -> Result<Layout>;
    async fn page(&self, req: Req, args: PageArgs) -> Result<PageAnswer>;
    async fn call(&self, req: Req, call: ServerFunction) -> Result<Value>;
}

#[async_trait]
impl Panel for crate::NotImplemented {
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
    pub struct Layout {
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
        providers: Vec<Element>,
        should_show_help_tooltips: bool,
        suppress_hydration_warning: bool,
        theme: String,
        theme_source: PreferenceSource,
        #[serde(skip_serializing_if = "Document::is_empty")]
        translations: Document,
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
    NotFound,
    Redirect { url: String },
    View(Box<PageView>),
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct PageView(view: Node, view_type: String) {
        client_config: Value,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        collection_icons: IndexMap<String, Node>,
        collection_slug: Option<String>,
        document_sub_view_type: Option<String>,
        global_slug: Option<String>,
        locale: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        meta: Document,
        permissions: Permissions,
        #[serde(skip_serializing_if = "Document::is_empty")]
        route_params: Document,
        template_class_name: Option<String>,
        template_props: Document,
        template_type: Option<TemplateType>,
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
        #[serde(deserialize_with = "present")]
        initial_value: Option<Value>,
        last_rendered_path: Option<String>,
        passes_condition: Option<bool>,
        rows: Option<Vec<Row>>,
        select_filter_options: Option<Vec<Value>>,
        valid: Option<bool>,
        #[serde(deserialize_with = "present")]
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
    #[serde(skip_serializing_if = "Option::is_none")]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub accessor: String,
    pub active: bool,
    #[serde(rename = "CustomLabel", skip_serializing_if = "Option::is_none")]
    pub custom_label: Option<Node>,
    pub field: Value,
    #[serde(rename = "Heading")]
    pub heading: Node,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_linked_column: Option<bool>,
    pub rendered_cells: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStateResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_config: Option<Value>,
    pub data: Page,
    pub preferences: Option<Document>,
    pub rendered_filters: IndexMap<String, Node>,
    pub state: Vec<Column>,
    #[serde(rename = "Table")]
    pub table: Node,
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
        redirect_after_delete: bool,
        redirect_after_duplicate: bool,
        redirect_after_restore: Option<bool>,
        search_params: Document,
        versions: Option<Document>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderDocumentResult {
    pub data: Option<Document>,
    #[serde(rename = "Document")]
    pub document: Node,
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
        redirect_after_delete: bool,
        redirect_after_duplicate: bool,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderListResult {
    #[serde(rename = "List")]
    pub list: Node,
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
    #[serde(skip_serializing_if = "Option::is_none")]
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
    use crate::{document, json};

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
