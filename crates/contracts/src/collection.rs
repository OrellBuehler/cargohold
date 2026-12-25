use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{
    Access, AccessArgs, AdminAccessArgs, AfterChangeArgs, AfterDeleteArgs, AfterErrorArgs,
    AfterErrorResult, AfterForgotPasswordArgs, AfterLogoutArgs, AfterMeArgs, AfterOperationArgs,
    AfterRefreshArgs, Auth, BaseFilterArgs, BeforeChangeArgs, BeforeDeleteArgs,
    BeforeOperationArgs, BeforeValidateArgs, CollectionVersions, Component, DbName, DocUrlArgs,
    Document, Drafts, Endpoint, Field, Function, HiddenArgs, Hook, IntoFunction, Label, Labels,
    LoginHookArgs, MeHookArgs, MeResult, OperationArgs, OperationResult, ReadHookArgs,
    RefreshHookArgs, RefreshResult, Select, SelectArgs, Sort, SyncFunction, Toggle, Upload,
    UrlArgs, Value, Where, json, macros::model, toggle::toggles,
};

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Collection(slug: String) {
        #[serde(skip_serializing_if = "CollectionAccess::is_empty")]
        access: CollectionAccess,
        admin: CollectionAdmin,
        auth: Toggle<Auth>,
        authorship: Toggle<Authorship>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        db_name: Option<DbName>,
        default_populate: Option<Select>,
        default_sort: Option<Sort>,
        disable_bulk_delete: bool,
        disable_bulk_edit: bool,
        disable_duplicate: Option<bool>,
        enable_query_presets: bool,
        endpoints: Toggle<Vec<Endpoint>>,
        fields: Vec<Field>,
        folders: Toggle<Hierarchy>,
        #[serde(rename = "generateFrontendURL")]
        frontend_url: async fn(UrlArgs) -> Option<String>,
        #[serde(rename = "graphQL")]
        graphql: Toggle<GraphqlCollection>,
        hierarchy: Toggle<Hierarchy>,
        #[serde(skip_serializing_if = "CollectionHooks::is_empty")]
        hooks: CollectionHooks,
        indexes: Vec<CompoundIndex>,
        labels: Option<Labels>,
        llm_instructions: Option<String>,
        lock_documents: Toggle<DocumentLocks>,
        orderable: bool,
        select: fn(SelectArgs) -> Option<Select>,
        tags: Toggle<Hierarchy>,
        timestamps: bool = true,
        trash: bool,
        typescript: Option<Typescript>,
        upload: Toggle<Upload>,
        versions: Toggle<CollectionVersions>,
    }
}

impl Collection {
    pub fn field(mut self, field: impl Into<Field>) -> Self {
        self.fields.push(field.into());
        self
    }

    pub fn index(mut self, index: CompoundIndex) -> Self {
        self.indexes.push(index);
        self
    }

    pub fn endpoint(mut self, endpoint: Endpoint) -> Self {
        if let Toggle::Enabled(endpoints) = &mut self.endpoints {
            endpoints.push(endpoint);
        } else {
            self.endpoints = Toggle::Enabled(vec![endpoint]);
        }
        self
    }

    pub fn drafts(mut self, drafts: impl Into<Toggle<Drafts>>) -> Self {
        let versions = match self.versions {
            Toggle::Enabled(versions) => versions,
            Toggle::Unset | Toggle::Disabled => CollectionVersions::new(),
        };
        self.versions = versions.drafts(drafts).into();
        self
    }

    pub fn admin_access<M>(mut self, access: impl IntoFunction<AdminAccessArgs, bool, M>) -> Self {
        self.access.admin = Some(access.into_function());
        self
    }
}

macro_rules! collection_access {
    ($($method:ident $field:ident)+) => {
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct CollectionAccess {
            #[serde(skip_serializing_if = "Option::is_none")]
            pub admin: Option<Function<AdminAccessArgs, bool>>,
            $(#[serde(skip_serializing_if = "Option::is_none")]
            pub $field: Option<Function<AccessArgs, Access>>,)+
        }

        impl CollectionAccess {
            pub fn is_empty(&self) -> bool {
                self.admin.is_none() $(&& self.$field.is_none())+
            }

            pub fn admin<M>(mut self, access: impl IntoFunction<AdminAccessArgs, bool, M>) -> Self {
                self.admin = Some(access.into_function());
                self
            }

            $(pub fn $field<M>(mut self, access: impl IntoFunction<AccessArgs, Access, M>) -> Self {
                self.$field = Some(access.into_function());
                self
            })+
        }

        impl Collection {
            $(pub fn $method<M>(mut self, access: impl IntoFunction<AccessArgs, Access, M>) -> Self {
                self.access.$field = Some(access.into_function());
                self
            })+
        }
    };
}

collection_access! {
    create_access create
    delete_access delete
    read_access read
    read_versions_access read_versions
    unlock_access unlock
    update_access update
    validate_access validate
}

macro_rules! collection_hooks {
    ($($hook:ident($args:ty) -> $output:ty;)+) => {
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct CollectionHooks {
            $(#[serde(skip_serializing_if = "Vec::is_empty")]
            pub $hook: Vec<Hook<$args, $output>>,)+
        }

        impl CollectionHooks {
            pub fn is_empty(&self) -> bool {
                $(self.$hook.is_empty())&&+
            }
        }

        impl Collection {
            $(pub fn $hook<M>(mut self, hook: impl IntoFunction<$args, $output, M>) -> Self {
                self.hooks.$hook.push(hook.into_function());
                self
            })+
        }
    };
}

collection_hooks! {
    after_change(AfterChangeArgs) -> Option<Document>;
    after_delete(AfterDeleteArgs) -> Option<Document>;
    after_error(AfterErrorArgs) -> Option<AfterErrorResult>;
    after_forgot_password(AfterForgotPasswordArgs) -> ();
    after_login(LoginHookArgs) -> Option<Document>;
    after_logout(AfterLogoutArgs) -> ();
    after_me(AfterMeArgs) -> Option<MeResult>;
    after_operation(AfterOperationArgs) -> Option<OperationResult>;
    after_read(ReadHookArgs) -> Option<Document>;
    after_refresh(AfterRefreshArgs) -> ();
    before_change(BeforeChangeArgs) -> Option<Document>;
    before_delete(BeforeDeleteArgs) -> ();
    before_login(LoginHookArgs) -> Option<Document>;
    before_operation(BeforeOperationArgs) -> Option<OperationArgs>;
    before_read(ReadHookArgs) -> Option<Document>;
    before_validate(BeforeValidateArgs) -> Option<Document>;
    me(MeHookArgs) -> Option<MeResult>;
    refresh(RefreshHookArgs) -> Option<RefreshResult>;
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct CollectionAdmin {
        base_filter: async fn(BaseFilterArgs) -> Option<Where>,
        base_list_filter: async fn(BaseFilterArgs) -> Option<Where>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        components: Document,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        default_columns: Vec<String>,
        default_document_layout: Option<String>,
        description: Option<Label>,
        disable_copy_to_locale: bool,
        enable_rich_text_link: bool = true,
        enable_rich_text_relationship: bool = true,
        #[serde(rename = "formatDocURL")]
        format_doc_url: async fn(DocUrlArgs) -> Option<String>,
        group: Option<Label>,
        group_by: bool,
        hidden: Option<Hidden>,
        #[serde(deserialize_with = "crate::data::one_or_many")]
        list_searchable_fields: Vec<String>,
        live_preview: Option<LivePreview>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        meta: Document,
        pagination: Pagination,
        preview: async fn(UrlArgs) -> Option<String>,
        use_as_thumbnail: Option<String>,
        use_as_title: Option<String>,
    }
}

impl CollectionAdmin {
    pub fn component(mut self, path: &str, component: impl Into<Component>) -> Self {
        set_component(&mut self.components, path, &component.into(), false);
        self
    }

    pub fn add_component(mut self, path: &str, component: impl Into<Component>) -> Self {
        set_component(&mut self.components, path, &component.into(), true);
        self
    }
}

pub(crate) fn set_component(
    components: &mut Document,
    path: &str,
    component: &Component,
    append: bool,
) {
    let (parent, rest) = path.split_once('.').unwrap_or((path, ""));
    let component_json = || json!(component);
    let entry = components.entry(parent).or_insert(Value::Null);
    match entry {
        Value::Object(children) if !rest.is_empty() => {
            set_component(children, rest, component, append);
        }
        _ if !rest.is_empty() => {
            let mut children = Document::new();
            set_component(&mut children, rest, component, append);
            *entry = Value::Object(children);
        }
        Value::Array(list) if append => list.push(component_json()),
        _ if append => *entry = Value::Array(vec![component_json()]),
        _ => *entry = component_json(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Hidden {
    Always(bool),
    Function(SyncFunction<HiddenArgs, bool>),
}

impl From<bool> for Hidden {
    fn from(hidden: bool) -> Self {
        Self::Always(hidden)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pagination {
    pub default_limit: i64,
    pub limits: Vec<i64>,
}

impl Default for Pagination {
    fn default() -> Self {
        Self {
            default_limit: 10,
            limits: vec![5, 10, 25, 50, 100],
        }
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct LivePreview {
        breakpoints: Vec<Breakpoint>,
        collections: Vec<String>,
        globals: Vec<String>,
        open_by_default: bool,
        url: Option<PreviewUrl>,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Breakpoint {
    pub height: Value,
    pub label: String,
    pub name: String,
    pub width: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PreviewUrl {
    Url(String),
    Function(Function<UrlArgs, Option<String>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Authorship {
    pub created_by: bool,
    pub updated_by: bool,
}

impl Default for Authorship {
    fn default() -> Self {
        Self {
            created_by: true,
            updated_by: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentLocks {
    pub duration: i64,
}

impl Default for DocumentLocks {
    fn default() -> Self {
        Self { duration: 300 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphqlCollection {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disable_mutations: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disable_queries: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plural_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub singular_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Typescript {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
}

model! {
    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct CompoundIndex {
        fields: Vec<String>,
        require_exists: Vec<String>,
        unique: bool,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Hierarchy {
        admin: HierarchyAdmin,
        allow_has_many: Option<bool>,
        collection_specific: Toggle<CollectionSpecific>,
        parent_field_name: Option<String>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        related_collections: IndexMap<String, RelatedCollection>,
        slug_field: Option<String>,
        slugify: fn(String) -> String,
        slug_path_field_name: Option<String>,
        title_path_field_name: Option<String>,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HierarchyAdmin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inject_sidebar_tab: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_limit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_header_button: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectionSpecific {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedCollection {
    pub field_name: String,
    pub has_many: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uses_header_picker: bool,
}

toggles!(
    Authorship,
    CollectionSpecific,
    DocumentLocks,
    GraphqlCollection,
    Hierarchy,
    Vec<Endpoint>,
);
