use std::sync::Arc;

use http::StatusCode;
use serde::Serialize;

use crate::{
    Document, DocumentRef, EntityConfig, Error, Field, Function, Id, Me, MeResult, OperationArgs,
    OperationResult, PathSegment, Refresh, RefreshResult, Req, SanitizedCollection,
    SanitizedGlobal, Select, SelectOption, User, Value, Where, function::outputs,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Create,
    Delete,
    Read,
    Update,
    Validate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldOperation {
    Create,
    Read,
    Update,
    Validate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HookOperation {
    Autosave,
    Count,
    CountVersions,
    Create,
    Delete,
    #[serde(rename = "deleteByID")]
    DeleteById,
    Find,
    #[serde(rename = "findByID")]
    FindById,
    FindDistinct,
    #[serde(rename = "findVersionByID")]
    FindVersionById,
    FindVersions,
    ForgotPassword,
    Login,
    Read,
    ReadDistinct,
    Refresh,
    ResetPassword,
    RestoreVersion,
    Unlock,
    Update,
    #[serde(rename = "updateByID")]
    UpdateById,
    Validate,
}

impl HookOperation {
    pub fn before_operation_name(self) -> Self {
        match self {
            Self::DeleteById => Self::Delete,
            Self::Find | Self::FindById | Self::FindVersionById | Self::FindVersions => Self::Read,
            Self::FindDistinct => Self::ReadDistinct,
            Self::UpdateById => Self::Update,
            other => other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AccessArgs {
    pub req: Req,
    pub slug: String,
    pub id: Option<Id>,
    pub data: Option<Arc<Document>>,
    pub is_reading_static_file: bool,
}

impl AccessArgs {
    pub fn new(req: &Req, slug: impl Into<String>) -> Self {
        Self {
            req: req.clone(),
            slug: slug.into(),
            id: None,
            data: None,
            is_reading_static_file: false,
        }
    }

    pub fn user(&self) -> Option<&User> {
        self.req.user.as_ref()
    }
}

#[derive(Clone, Debug)]
pub struct AdminAccessArgs {
    pub req: Req,
    pub slug: String,
}

#[derive(Clone, Debug)]
pub struct FieldAccessArgs {
    pub req: Req,
    pub entity: EntityConfig,
    pub id: Option<Id>,
    pub data: Option<Arc<Document>>,
    pub doc: Option<Arc<Document>>,
    pub sibling_data: Option<DocumentRef>,
    pub block_data: Option<DocumentRef>,
}

#[derive(Clone, Debug)]
pub struct ConditionArgs {
    pub data: Arc<Document>,
    pub sibling_data: DocumentRef,
    pub block_data: Option<DocumentRef>,
    pub operation: FieldOperation,
    pub path: Vec<PathSegment>,
    pub user: Option<User>,
}

#[derive(Clone, Debug)]
pub struct DefaultValueArgs {
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct FilterOptionsArgs {
    pub req: Req,
    pub id: Option<Id>,
    pub relation_to: Option<String>,
    pub data: Arc<Document>,
    pub sibling_data: DocumentRef,
    pub block_data: Option<DocumentRef>,
}

#[derive(Clone, Debug)]
pub struct SelectFilterOptionsArgs {
    pub req: Req,
    pub options: Vec<SelectOption>,
    pub data: Arc<Document>,
    pub sibling_data: DocumentRef,
}

#[derive(Clone, Debug)]
pub struct SlugifyArgs {
    pub req: Req,
    pub data: Arc<Document>,
    pub value_to_slugify: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct JsonSchemaArgs {
    pub json_schema: Value,
    pub variant: SchemaVariant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaVariant {
    Input,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaPurpose {
    Discovery,
    Validation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidateEvent {
    Change,
    Submit,
}

#[derive(Clone, Debug)]
pub struct ValidateArgs {
    pub value: Option<Value>,
    pub req: Req,
    pub field: Field,
    pub entity: Option<EntityConfig>,
    pub id: Option<Id>,
    pub operation: Option<FieldOperation>,
    pub event: Option<ValidateEvent>,
    pub override_access: bool,
    pub path: Vec<PathSegment>,
    pub previous_value: Option<Value>,
    pub preferences: Option<Arc<Document>>,
    pub data: Arc<Document>,
    pub sibling_data: DocumentRef,
    pub block_data: Option<DocumentRef>,
}

#[derive(Clone, Debug)]
pub struct FieldHookArgs {
    pub value: Option<Value>,
    pub req: Req,
    pub field: Field,
    pub sibling_fields: Vec<Field>,
    pub entity: EntityConfig,
    pub operation: Option<FieldOperation>,
    pub path: Vec<PathSegment>,
    pub schema_path: Vec<String>,
    pub index_path: Vec<usize>,
    pub data: Option<Arc<Document>>,
    pub sibling_data: DocumentRef,
    pub block_data: Option<DocumentRef>,
    pub original_doc: Option<Arc<Document>>,
    pub sibling_doc_with_locales: Option<DocumentRef>,
    pub previous_doc: Option<Arc<Document>>,
    pub previous_sibling_doc: Option<DocumentRef>,
    pub previous_value: Option<Value>,
    pub current_depth: Option<i64>,
    pub depth: Option<i64>,
    pub draft: bool,
    pub find_many: bool,
    pub override_access: bool,
    pub show_hidden_fields: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldHookOutput {
    pub value: Option<Value>,
    pub data: Vec<(String, Option<Value>)>,
    pub sibling_data: Vec<(String, Option<Value>)>,
}

impl FieldHookOutput {
    pub fn value(value: impl Into<Value>) -> Self {
        Self {
            value: Some(value.into()),
            ..Self::default()
        }
    }

    pub fn set(mut self, path: impl Into<String>, value: impl Into<Value>) -> Self {
        self.data.push((path.into(), Some(value.into())));
        self
    }

    pub fn remove(mut self, path: impl Into<String>) -> Self {
        self.data.push((path.into(), None));
        self
    }

    pub fn set_sibling(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.sibling_data.push((name.into(), Some(value.into())));
        self
    }

    pub fn remove_sibling(mut self, name: impl Into<String>) -> Self {
        self.sibling_data.push((name.into(), None));
        self
    }
}

pub type Hook<A, R = Option<Document>> = Function<A, R>;

#[derive(Clone, Debug)]
pub struct BeforeOperationArgs {
    pub args: OperationArgs,
    pub operation: HookOperation,
    pub entity: EntityConfig,
    pub override_access: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterOperationArgs {
    pub args: OperationArgs,
    pub result: OperationResult,
    pub operation: HookOperation,
    pub collection: Arc<SanitizedCollection>,
    pub override_access: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct BeforeValidateArgs {
    pub data: Document,
    pub original_doc: Option<Arc<Document>>,
    pub operation: Operation,
    pub collection: Arc<SanitizedCollection>,
    pub draft: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct BeforeChangeArgs {
    pub data: Document,
    pub original_doc: Option<Arc<Document>>,
    pub operation: Operation,
    pub collection: Arc<SanitizedCollection>,
    pub draft: bool,
    pub override_access: bool,
    pub override_lock: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterChangeArgs {
    pub doc: Document,
    pub data: Arc<Document>,
    pub previous_doc: Option<Arc<Document>>,
    pub operation: Operation,
    pub collection: Arc<SanitizedCollection>,
    pub draft: bool,
    pub override_access: bool,
    pub select: Option<Arc<Select>>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct ReadHookArgs {
    pub doc: Document,
    pub query: Option<Arc<Where>>,
    pub find_many: bool,
    pub collection: Arc<SanitizedCollection>,
    pub override_access: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct BeforeDeleteArgs {
    pub id: Id,
    pub collection: Arc<SanitizedCollection>,
    pub override_access: bool,
    pub override_lock: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterDeleteArgs {
    pub id: Id,
    pub doc: Document,
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct LoginHookArgs {
    pub user: Document,
    pub token: Option<String>,
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterLogoutArgs {
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterMeArgs {
    pub response: MeResult,
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterRefreshArgs {
    pub exp: i64,
    pub token: String,
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterForgotPasswordArgs {
    pub args: OperationArgs,
    pub collection: Arc<SanitizedCollection>,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct MeHookArgs {
    pub args: Me,
    pub user: Document,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct RefreshHookArgs {
    pub args: Refresh,
    pub user: Document,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct AfterErrorArgs {
    pub error: Arc<Error>,
    pub result: Option<Value>,
    pub graphql_result: Option<Value>,
    pub collection: Option<Arc<SanitizedCollection>>,
    pub req: Req,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AfterErrorResult {
    pub graphql_result: Option<Value>,
    pub response: Option<Document>,
    pub status: Option<StatusCode>,
}

#[derive(Clone, Debug)]
pub struct GlobalBeforeValidateArgs {
    pub data: Document,
    pub original_doc: Option<Arc<Document>>,
    pub operation: Operation,
    pub global: Arc<SanitizedGlobal>,
    pub draft: bool,
    pub override_access: bool,
    pub override_lock: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct GlobalAfterChangeArgs {
    pub doc: Document,
    pub data: Arc<Document>,
    pub previous_doc: Option<Arc<Document>>,
    pub global: Arc<SanitizedGlobal>,
    pub draft: bool,
    pub override_access: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct GlobalReadHookArgs {
    pub doc: Document,
    pub query: Option<Arc<Where>>,
    pub find_many: bool,
    pub global: Arc<SanitizedGlobal>,
    pub override_access: bool,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct UrlArgs {
    pub req: Req,
    pub data: Arc<Document>,
    pub entity: EntityConfig,
    pub frontend_url: Option<String>,
    pub token: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DocUrlArgs {
    pub req: Req,
    pub doc: Document,
    pub collection_slug: String,
    pub default_url: String,
    pub view_type: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BaseFilterArgs {
    pub req: Req,
    pub limit: i64,
    pub page: i64,
    pub sort: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SelectArgs {
    pub req: Req,
    pub operation: HookOperation,
    pub select: Option<Select>,
}

#[derive(Clone, Debug)]
pub struct HiddenArgs {
    pub user: Option<User>,
}

#[derive(Clone, Debug)]
pub struct ComponentDataArgs {
    pub req: Req,
    pub collection_slug: Option<String>,
    pub global_slug: Option<String>,
    pub id: Option<Id>,
    pub view_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ComponentData {
    Props(Document),
    Redirect(String),
}

#[derive(Clone, Debug)]
pub struct AuthEmailArgs {
    pub req: Req,
    pub token: String,
    pub user: Document,
}

outputs! {
    () => FieldHookOutput: |()| FieldHookOutput::default();
    FieldHookOutput => FieldHookOutput: |output| output;
    Value => FieldHookOutput: |value| FieldHookOutput::value(value);
    Option<Value> => FieldHookOutput: |value| FieldHookOutput { value, ..FieldHookOutput::default() };
    () => Option<OperationArgs>: |()| None;
    OperationArgs => Option<OperationArgs>: |args| Some(args);
    Option<OperationArgs> => Option<OperationArgs>: |args| args;
    () => Option<OperationResult>: |()| None;
    OperationResult => Option<OperationResult>: |result| Some(result);
    Option<OperationResult> => Option<OperationResult>: |result| result;
    () => Option<AfterErrorResult>: |()| None;
    AfterErrorResult => Option<AfterErrorResult>: |result| Some(result);
    Option<AfterErrorResult> => Option<AfterErrorResult>: |result| result;
    () => Option<MeResult>: |()| None;
    Option<MeResult> => Option<MeResult>: |result| result;
    Option<RefreshResult> => Option<RefreshResult>: |result| result;
    Vec<SelectOption> => Vec<SelectOption>: |options| options;
    ComponentData => ComponentData: |data| data;
    Document => ComponentData: |props| ComponentData::Props(props);
    Vec<String> => Vec<String>: |texts| texts;
    Vec<String> => Option<Vec<String>>: |slugs| Some(slugs);
    Option<Vec<String>> => Option<Vec<String>>: |slugs| slugs;
}
