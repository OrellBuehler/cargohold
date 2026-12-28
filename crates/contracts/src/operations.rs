use std::sync::Arc;

use async_trait::async_trait;
use http::HeaderMap;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, Serializer};
use tracing::{Instrument, field::Empty, info_span};

use crate::{
    CollectionPermissions, DataLoader, DistinctPage, Document, EntityConfig, Error, FallbackLocale,
    FieldError, FieldOperation, File, GlobalPermissions, Id, Joins, Locale, Locales, Page, Panel,
    Permissions, Populate, Req, RequestOptions, Result, SanitizedCollection, Select, Sort, Traced,
    User, Value, Where,
    macros::model,
    record_error, spans,
    trace::{Target, first_text},
};

macro_rules! args {
    ($(pub struct $name:ident($($req:ident: $req_ty:ty),*) { $($body:tt)* })+) => {
        $(
            model! {
                #[derive(Clone, Debug, Serialize, Deserialize)]
                pub struct $name($($req: $req_ty),*) {
                    $($body)*
                    #[serde(flatten)]
                    request: RequestOptions,
                }
            }

            impl Target for $name {
                fn target(&self) -> &str {
                    first_text(&[$(&self.$req),*])
                }
            }

            impl $name {
                pub fn req(mut self, req: &Req) -> Self {
                    self.request.req = Some(req.clone());
                    self
                }

                pub fn user(mut self, user: impl Into<Option<User>>) -> Self {
                    self.request.user = Some(user.into());
                    self
                }

                pub fn locale(mut self, locale: impl Into<Locale>) -> Self {
                    self.request.locale = Some(locale.into());
                    self
                }

                pub fn fallback_locale(mut self, locale: impl Into<FallbackLocale>) -> Self {
                    self.request.fallback_locale = Some(locale.into());
                    self
                }

                pub fn context(mut self, context: Document) -> Self {
                    self.request.context = Some(context);
                    self
                }
            }
        )+

        #[derive(Clone, Debug)]
        pub enum OperationArgs {
            $($name(Box<$name>),)+
        }

        $(
            impl From<$name> for OperationArgs {
                fn from(args: $name) -> Self {
                    Self::$name(Box::new(args))
                }
            }

            impl TryFrom<OperationArgs> for $name {
                type Error = Error;

                fn try_from(args: OperationArgs) -> Result<Self> {
                    match args {
                        OperationArgs::$name(args) => Ok(*args),
                        _ => Err(Error::internal(
                            "A beforeOperation hook returned the arguments of another operation.",
                        )),
                    }
                }
            }
        )+
    };
}

args! {
    pub struct Find(collection: String) {
        current_depth: Option<i64>,
        depth: Option<i64>,
        disable_errors: bool,
        draft: bool,
        include_lock_status: bool,
        joins: Option<Joins>,
        limit: Option<i64>,
        override_access: bool,
        page: Option<i64>,
        pagination: bool = true,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        sort: Option<Sort>,
        trash: bool,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct FindById(collection: String, id: Id) {
        current_depth: Option<i64>,
        data: Option<Document>,
        depth: Option<i64>,
        disable_errors: bool,
        draft: bool,
        flatten_locales: bool = true,
        include_lock_status: bool,
        joins: Option<Joins>,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        trash: bool,
    }

    pub struct FindDistinct(collection: String, field: String) {
        depth: Option<i64>,
        disable_errors: bool,
        limit: Option<i64>,
        override_access: bool,
        page: Option<i64>,
        populate: Option<Populate>,
        show_hidden_fields: bool,
        sort: Option<Sort>,
        trash: bool,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct Count(collection: String) {
        disable_errors: bool,
        override_access: bool,
        trash: bool,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct Create(collection: String, data: Document) {
        autosave: bool,
        depth: Option<i64>,
        disable_transaction: bool,
        disable_verification_email: bool,
        draft: bool,
        #[serde(rename = "duplicateFromID")]
        duplicate_from_id: Option<Id>,
        #[serde(skip)]
        file: Option<File>,
        override_access: bool,
        overwrite_existing_files: bool,
        populate: Option<Populate>,
        publish_all_locales: Option<bool>,
        select: Option<Select>,
        selected_locales: Option<Vec<String>>,
        show_hidden_fields: bool,
    }

    pub struct Duplicate(collection: String, id: Id) {
        autosave: bool,
        data: Document,
        depth: Option<i64>,
        disable_transaction: bool,
        draft: bool,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        selected_locales: Option<Vec<String>>,
        show_hidden_fields: bool,
    }

    pub struct Update(collection: String, data: Document) {
        autosave: bool,
        depth: Option<i64>,
        disable_transaction: bool,
        disable_verification_email: bool,
        draft: bool,
        #[serde(skip)]
        file: Option<File>,
        limit: Option<i64>,
        override_access: bool,
        override_lock: bool = true,
        overwrite_existing_files: bool,
        populate: Option<Populate>,
        publish_all_locales: Option<bool>,
        select: Option<Select>,
        show_hidden_fields: bool,
        sort: Option<Sort>,
        trash: bool,
        unpublish_all_locales: bool,
        #[serde(rename = "where")]
        filter: Option<Where>,
    }

    pub struct UpdateById(collection: String, id: Id, data: Document) {
        autosave: bool,
        depth: Option<i64>,
        disable_transaction: bool,
        disable_verification_email: bool,
        draft: bool,
        #[serde(skip)]
        file: Option<File>,
        override_access: bool,
        override_lock: bool = true,
        overwrite_existing_files: bool,
        populate: Option<Populate>,
        publish_all_locales: Option<bool>,
        select: Option<Select>,
        show_hidden_fields: bool,
        trash: bool,
        unpublish_all_locales: bool,
    }

    pub struct Delete(collection: String) {
        depth: Option<i64>,
        disable_transaction: bool,
        override_access: bool,
        override_lock: bool = true,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        trash: bool,
        #[serde(rename = "where")]
        filter: Option<Where>,
    }

    pub struct DeleteById(collection: String, id: Id) {
        depth: Option<i64>,
        disable_transaction: bool,
        override_access: bool,
        override_lock: bool = true,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        trash: bool,
    }

    pub struct Validate(collection: String) {
        data: Option<Document>,
        draft: bool,
        id: Option<Id>,
        #[serde(rename = "locale")]
        locales: Option<Locales>,
        override_access: bool,
        trash: bool,
    }

    pub struct RenameFile(collection: String, id: Id, filename: String) {
        depth: Option<i64>,
        disable_transaction: bool,
        draft: bool,
        override_access: bool,
    }

    pub struct FindVersions(collection: String) {
        depth: Option<i64>,
        limit: Option<i64>,
        override_access: bool,
        page: Option<i64>,
        pagination: bool = true,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        sort: Option<Sort>,
        trash: bool,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct FindVersionById(collection: String, id: Id) {
        current_depth: Option<i64>,
        depth: Option<i64>,
        disable_errors: bool,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        trash: bool,
    }

    pub struct CountVersions(collection: String) {
        disable_errors: bool,
        override_access: bool,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct RestoreVersion(collection: String, id: Id) {
        current_depth: Option<i64>,
        depth: Option<i64>,
        disable_errors: bool,
        disable_transaction: bool,
        draft: bool,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
    }

    pub struct FindGlobal(slug: String) {
        data: Option<Document>,
        depth: Option<i64>,
        disable_errors: bool,
        draft: bool,
        flatten_locales: bool = true,
        include_lock_status: bool,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
    }

    pub struct UpdateGlobal(slug: String, data: Document) {
        autosave: bool,
        depth: Option<i64>,
        disable_transaction: bool,
        draft: bool,
        override_access: bool,
        override_lock: bool = true,
        populate: Option<Populate>,
        publish_all_locales: Option<bool>,
        select: Option<Select>,
        show_hidden_fields: bool,
        unpublish_all_locales: bool,
    }

    pub struct ValidateGlobal(slug: String) {
        data: Option<Document>,
        draft: bool,
        #[serde(rename = "locale")]
        locales: Option<Locales>,
        override_access: bool,
    }

    pub struct FindGlobalVersions(slug: String) {
        depth: Option<i64>,
        limit: Option<i64>,
        override_access: bool,
        page: Option<i64>,
        pagination: bool = true,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct FindGlobalVersionById(slug: String, id: Id) {
        current_depth: Option<i64>,
        depth: Option<i64>,
        disable_errors: bool,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
    }

    pub struct CountGlobalVersions(global: String) {
        disable_errors: bool,
        override_access: bool,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct RestoreGlobalVersion(slug: String, id: Id) {
        depth: Option<i64>,
        draft: bool,
        override_access: bool,
        populate: Option<Populate>,
        show_hidden_fields: bool,
    }

    pub struct Login(collection: String, data: Document) {
        depth: Option<i64>,
        override_access: bool,
        show_hidden_fields: bool,
    }

    pub struct Logout(collection: String) {
        all_sessions: bool,
    }

    pub struct Me(collection: String) {
        current_token: Option<String>,
        depth: Option<i64>,
        draft: bool,
        joins: Option<Joins>,
        populate: Option<Populate>,
        select: Option<Select>,
    }

    pub struct Refresh(collection: String) {
        refresh_token: Option<String>,
    }

    pub struct RegisterFirstUser(collection: String, data: Document) {}

    pub struct ForgotPassword(collection: String, data: Document) {
        disable_email: bool,
        expiration: Option<i64>,
        override_access: bool,
    }

    pub struct ResetPassword(collection: String, data: Document) {
        depth: Option<i64>,
        override_access: bool,
    }

    pub struct Unlock(collection: String, data: Document) {
        override_access: bool,
    }

    pub struct VerifyEmail(collection: String, token: String) {}

    pub struct HasFirstUser(collection: String) {}

    pub struct Permission() {}

    pub struct DocumentPermission(collection: String) {
        id: Option<Id>,
        data: Option<Document>,
    }

    pub struct GlobalPermission(slug: String) {
        data: Option<Document>,
    }

    pub struct QueueJob() {
        input: Document,
        meta: Option<Document>,
        override_access: bool,
        queue: Option<String>,
        task: Option<String>,
        wait_until: Option<String>,
        workflow: Option<String>,
    }

    pub struct RunJobs() {
        all_queues: bool,
        id: Option<Id>,
        limit: Option<i64>,
        override_access: bool,
        processing_order: Option<Sort>,
        queue: Option<String>,
        sequential: bool,
        silent: Option<Value>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct CancelJobs() {
        id: Option<Id>,
        override_access: bool,
        queue: Option<String>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct HandleSchedules() {
        all_queues: bool,
        queue: Option<String>,
    }
}

macro_rules! traced {
    ($(pub trait $trait:ident { $($method:ident($args:ty) -> $output:ty;)+ })+) => {
        operations! { $(pub trait $trait { $($method($args) -> $output;)+ })+ }

        $(
            #[async_trait]
            impl $trait for Traced<dyn $trait> {
                $(async fn $method(&self, req: Req, args: $args) -> Result<$output> {
                    let name = stringify!($method);
                    let target = args.target();
                    let span = info_span!(
                        spans::OPERATION,
                        otel.name = format!("{name} {target}").trim_end(),
                        otel.status_code = Empty,
                        otel.status_description = Empty,
                        cargohold.operation = name,
                        cargohold.target = Some(target).filter(|target| !target.is_empty()),
                        error.type = Empty,
                    );
                    let result = self.0.$method(req, args).instrument(span.clone()).await;
                    result.inspect_err(|error| record_error(&span, error))
                })+
            }
        )+
    };
}

macro_rules! operations {
    ($(pub trait $trait:ident { $($method:ident($args:ty) -> $output:ty;)+ })+) => {
        $(
            #[async_trait]
            pub trait $trait: Send + Sync {
                $(async fn $method(&self, req: Req, args: $args) -> Result<$output> {
                    let _ = (req, args);
                    Err(Error::not_implemented(concat!("operation ", stringify!($method))))
                })+
            }

            impl $trait for NotImplemented {}
        )+
    };
}

#[derive(Clone, Copy, Debug)]
pub struct NotImplemented;

traced! {
    pub trait ReadOperations {
        find(Find) -> Page;
        find_by_id(FindById) -> Option<Document>;
        find_distinct(FindDistinct) -> DistinctPage;
        count(Count) -> TotalDocs;
    }

    pub trait WriteOperations {
        create(Create) -> Document;
        duplicate(Duplicate) -> Document;
        update(Update) -> BulkResult;
        update_by_id(UpdateById) -> Document;
        delete(Delete) -> BulkResult;
        delete_by_id(DeleteById) -> Document;
        validate(Validate) -> ValidationResult;
        rename_file(RenameFile) -> Document;
    }

    pub trait VersionOperations {
        find_versions(FindVersions) -> Page;
        find_version_by_id(FindVersionById) -> Option<Document>;
        count_versions(CountVersions) -> TotalDocs;
        restore_version(RestoreVersion) -> Document;
    }

    pub trait GlobalOperations {
        find_global(FindGlobal) -> Option<Document>;
        update_global(UpdateGlobal) -> Document;
        validate_global(ValidateGlobal) -> ValidationResult;
        find_global_versions(FindGlobalVersions) -> Page;
        find_global_version_by_id(FindGlobalVersionById) -> Option<Document>;
        count_global_versions(CountGlobalVersions) -> TotalDocs;
        restore_global_version(RestoreGlobalVersion) -> Document;
    }

    pub trait AuthOperations {
        authenticate(Authenticate) -> Authenticated;
        login(Login) -> LoginResult;
        logout(Logout) -> bool;
        me(Me) -> MeResult;
        refresh(Refresh) -> RefreshResult;
        register_first_user(RegisterFirstUser) -> LoginResult;
        has_first_user(HasFirstUser) -> bool;
        forgot_password(ForgotPassword) -> Option<String>;
        reset_password(ResetPassword) -> LoginResult;
        unlock(Unlock) -> bool;
        verify_email(VerifyEmail) -> bool;
        permissions(Permission) -> Permissions;
        document_permissions(DocumentPermission) -> CollectionPermissions;
        global_permissions(GlobalPermission) -> GlobalPermissions;
    }

    pub trait JobOperations {
        queue(QueueJob) -> Document;
        run(RunJobs) -> RunJobsResult;
        cancel(CancelJobs) -> ();
        handle_schedules(HandleSchedules) -> HandledSchedules;
    }
}

operations! {
    pub trait FileOperations {
        restore_files(RestoreFiles) -> Document;
        remove_version_files(RemoveVersionFiles) -> ();
        uploaded_file(UploadedFile) -> File;
    }

    pub trait FieldPipeline {
        before_duplicate(BeforeDuplicateFields) -> Document;
        before_validate(BeforeValidateFields) -> ValidatedFields;
        before_change(BeforeChangeFields) -> ChangedFields;
        after_change(AfterChangeFields) -> Document;
        after_read(AfterReadFields) -> Document;
    }
}

#[derive(Clone)]
pub struct Operations {
    pub read: Arc<dyn ReadOperations>,
    pub write: Arc<dyn WriteOperations>,
    pub versions: Arc<dyn VersionOperations>,
    pub globals: Arc<dyn GlobalOperations>,
    pub auth: Arc<dyn AuthOperations>,
    pub jobs: Arc<dyn JobOperations>,
    pub files: Arc<dyn FileOperations>,
    pub fields: Arc<dyn FieldPipeline>,
    pub panel: Arc<dyn Panel>,
    pub data_loader: fn() -> Arc<dyn DataLoader>,
}

impl Default for Operations {
    fn default() -> Self {
        Self {
            read: Arc::new(NotImplemented),
            write: Arc::new(NotImplemented),
            versions: Arc::new(NotImplemented),
            globals: Arc::new(NotImplemented),
            auth: Arc::new(NotImplemented),
            jobs: Arc::new(NotImplemented),
            files: Arc::new(NotImplemented),
            fields: Arc::new(NotImplemented),
            panel: Arc::new(NotImplemented),
            data_loader: || Arc::new(NotImplemented),
        }
    }
}

#[async_trait]
impl DataLoader for NotImplemented {
    async fn load(&self, _req: &Req, _args: crate::Load) -> Result<Option<Document>> {
        Err(Error::not_implemented("data loader"))
    }

    async fn find(&self, _req: &Req, _args: Find) -> Result<Page> {
        Err(Error::not_implemented("data loader"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotalDocs {
    pub total_docs: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BulkResult {
    pub docs: Vec<Document>,
    pub errors: Vec<BulkError>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkError {
    pub id: Id,
    pub is_public: bool,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ValidationResult {
    pub errors: Vec<FieldError>,
    pub valid: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Authenticate {
    pub headers: Arc<HeaderMap>,
    pub can_set_headers: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Authenticated {
    pub user: Option<User>,
    pub response_headers: HeaderMap,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoginResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<User>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub user: Option<User>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RefreshResult {
    pub exp: i64,
    pub refreshed_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub set_cookie: bool,
    pub user: User,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunJobsResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_status: Option<IndexMap<String, Value>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_jobs_remaining: bool,
    pub remaining_jobs_from_queried: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandledSchedules {
    pub errored: Vec<Value>,
    pub queued: Vec<Value>,
    pub skipped: Vec<Value>,
}

#[derive(Clone, Debug)]
pub enum OperationResult {
    Page(Page),
    DistinctPage(DistinctPage),
    TotalDocs(TotalDocs),
    Document(Document),
    Bulk(BulkResult),
    Validation(ValidationResult),
    Login(LoginResult),
    Refresh(RefreshResult),
    Token(Option<String>),
}

impl Serialize for OperationResult {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Page(result) => result.serialize(serializer),
            Self::DistinctPage(result) => result.serialize(serializer),
            Self::TotalDocs(result) => result.serialize(serializer),
            Self::Document(result) => result.serialize(serializer),
            Self::Bulk(result) => result.serialize(serializer),
            Self::Validation(result) => result.serialize(serializer),
            Self::Login(result) => result.serialize(serializer),
            Self::Refresh(result) => result.serialize(serializer),
            Self::Token(result) => result.serialize(serializer),
        }
    }
}

macro_rules! operation_results {
    ($($variant:ident($ty:ty),)+) => {
        $(
            impl From<$ty> for OperationResult {
                fn from(result: $ty) -> Self {
                    Self::$variant(result)
                }
            }

            impl TryFrom<OperationResult> for $ty {
                type Error = Error;

                fn try_from(result: OperationResult) -> Result<Self> {
                    match result {
                        OperationResult::$variant(result) => Ok(result),
                        _ => Err(Error::internal(
                            "An afterOperation hook returned the result of another operation.",
                        )),
                    }
                }
            }
        )+
    };
}

operation_results! {
    Page(Page),
    DistinctPage(DistinctPage),
    TotalDocs(TotalDocs),
    Document(Document),
    Bulk(BulkResult),
    Validation(ValidationResult),
    Login(LoginResult),
    Refresh(RefreshResult),
    Token(Option<String>),
}

#[derive(Clone, Debug)]
pub struct RestoreFiles {
    pub collection: Arc<SanitizedCollection>,
    pub id: Id,
    pub current: Document,
    pub selected: Document,
}

#[derive(Clone, Debug)]
pub struct UploadedFile {
    pub collection: Arc<SanitizedCollection>,
    pub file: Value,
}

#[derive(Clone, Debug)]
pub struct RemoveVersionFiles {
    pub collection: Arc<SanitizedCollection>,
    pub versions: Vec<Document>,
}

#[derive(Clone, Debug)]
pub struct BeforeDuplicateFields {
    pub entity: EntityConfig,
    pub id: Option<Id>,
    pub doc: Document,
    pub override_access: bool,
}

#[derive(Clone, Debug)]
pub struct BeforeValidateFields {
    pub entity: EntityConfig,
    pub id: Option<Id>,
    pub data: Document,
    pub doc: Option<Arc<Document>>,
    pub doc_for_hooks: Option<Arc<Document>>,
    pub draft: bool,
    pub operation: FieldOperation,
    pub override_access: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ValidatedFields {
    pub data: Document,
    pub denied: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BeforeChangeFields {
    pub entity: EntityConfig,
    pub id: Option<Id>,
    pub data: Document,
    pub doc: Arc<Document>,
    pub doc_with_locales: Arc<Document>,
    pub draft: bool,
    pub fields_to_validate: Option<Vec<String>>,
    pub is_validation: bool,
    pub operation: FieldOperation,
    pub override_access: bool,
    pub skip_hooks: bool,
    pub skip_validation: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ChangedFields {
    pub data: Document,
    pub data_for_locale: Option<Document>,
}

impl ChangedFields {
    pub fn data_for_locale(&self) -> &Document {
        self.data_for_locale.as_ref().unwrap_or(&self.data)
    }
}

#[derive(Clone, Debug)]
pub struct AfterChangeFields {
    pub entity: EntityConfig,
    pub data: Arc<Document>,
    pub doc: Document,
    pub draft: bool,
    pub operation: FieldOperation,
    pub previous_doc: Arc<Document>,
}

#[derive(Clone, Debug)]
pub struct AfterReadFields {
    pub entity: EntityConfig,
    pub current_depth: i64,
    pub depth: i64,
    pub doc: Document,
    pub draft: bool,
    pub fallback_locale: Option<FallbackLocale>,
    pub find_many: bool,
    pub flatten_locales: bool,
    pub locale: Option<Locale>,
    pub override_access: bool,
    pub populate: Option<Arc<Populate>>,
    pub select: Option<Arc<Select>>,
    pub show_hidden_fields: bool,
    pub trigger_hooks: bool,
}

impl AfterReadFields {
    pub fn new(entity: EntityConfig, doc: Document) -> Self {
        Self {
            entity,
            current_depth: 1,
            depth: 0,
            doc,
            draft: false,
            fallback_locale: None,
            find_many: false,
            flatten_locales: true,
            locale: None,
            override_access: false,
            populate: None,
            select: None,
            show_hidden_fields: false,
            trigger_hooks: true,
        }
    }
}
