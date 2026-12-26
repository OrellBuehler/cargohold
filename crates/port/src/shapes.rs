pub mod plugins;
pub mod storage;

pub use plugins::{
    BEFORE_EXPORT, BEFORE_IMPORT, BUILTIN_OAUTH, CURRENCY, EXTERNAL_OAUTH, MCP_TOOL,
    OfficialPlugin, PAYMENT_ADAPTER, PLUGIN_NAMES, PLUGINS, PRIORITY, STRIPE_ADAPTER,
};

pub struct Prop {
    pub key: &'static str,
    pub setter: &'static str,
    pub kind: Kind,
}

const fn prop(key: &'static str, setter: &'static str, kind: Kind) -> Prop {
    Prop { key, setter, kind }
}

pub struct Shape {
    pub name: &'static str,
    pub new: &'static [(&'static str, Kind)],
    pub props: &'static [Prop],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Signature {
    pub args: &'static str,
    pub output: &'static str,
    pub fallback: Option<&'static str>,
    pub can_throw: bool,
    pub is_sync: bool,
}

const fn asynchronous(args: &'static str, output: &'static str) -> Signature {
    Signature {
        args,
        output,
        fallback: None,
        can_throw: true,
        is_sync: false,
    }
}

const fn synchronous(
    args: &'static str,
    output: &'static str,
    fallback: &'static str,
) -> Signature {
    Signature {
        args,
        output,
        fallback: Some(fallback),
        can_throw: false,
        is_sync: true,
    }
}

const fn throwing(args: &'static str, output: &'static str, fallback: &'static str) -> Signature {
    Signature {
        can_throw: true,
        ..synchronous(args, output, fallback)
    }
}

#[derive(Clone, Copy)]
pub enum Change {
    Blocks,
    Collection(&'static str),
    Field(&'static str),
    Fields(&'static str),
    Override(&'static str),
    Priorities,
    Select,
}

#[derive(Clone, Copy)]
pub enum Kind {
    Always(&'static Signature),
    Args(&'static [(&'static str, Kind)]),
    Block,
    Bool,
    Called(&'static str, &'static Signature),
    Changes(Change),
    CloudCollections,
    Collation,
    Collection,
    Component,
    Components,
    Concurrency,
    Cors,
    Count,
    Currency,
    Custom,
    Database,
    DbName,
    DefaultValue,
    Document,
    Each(&'static Kind),
    Editor,
    Email,
    Endpoint,
    Endpoints,
    Entries(&'static Kind),
    Enumeration(&'static str, &'static [(&'static str, &'static str)]),
    Field,
    FilterOptions,
    Flag,
    Float,
    Function(&'static Signature),
    Global,
    Group(&'static [Prop]),
    Handler(&'static Signature),
    Handlers(&'static Signature),
    Int,
    Json,
    JsonSchema,
    Jsx,
    KeyValue,
    Label,
    Labels,
    Languages,
    List(&'static Kind),
    Locale,
    Map(&'static Kind),
    Maybe(&'static Kind),
    Milliseconds,
    MongodbClient,
    Not,
    Or(&'static Kind, &'static Kind),
    Oauth,
    Path,
    PaymentMethods,
    Plugin,
    Port,
    Present,
    ProcessingOrder,
    SaveToJwt,
    Select,
    Sentry,
    Shape(&'static Shape),
    Skip,
    SmtpLogin,
    SmtpOptions,
    SmtpService,
    SmtpTransport,
    Sort,
    Storage,
    Struct(&'static Shape),
    Text,
    Texts,
    Timezone,
    Toggle(&'static Kind),
    Tools,
    Transformers,
    Uri,
    Usize,
    Variant(&'static str, &'static Kind),
    Virtual,
    Where,
    WithMetadata,
}

use Kind::{
    Bool, Component, Components, Document, Each, Flag, Float, Function, Group, Int, Json, Label,
    Labels, List, Maybe, Or, Skip, Sort, Text, Toggle, Variant, Where,
};

pub static ACCESS: Signature = asynchronous("AccessArgs", "Access");
pub static ADMIN_ACCESS: Signature = asynchronous("AdminAccessArgs", "bool");
pub static FIELD_ACCESS: Signature = asynchronous("FieldAccessArgs", "bool");
pub static FIELD_HOOK: Signature = asynchronous("FieldHookArgs", "FieldHookOutput");
pub static VALIDATE: Signature = asynchronous("ValidateArgs", "Validity");
pub static CONDITION: Signature = synchronous("ConditionArgs", "bool", "true");
pub static DEFAULT_VALUE: Signature = asynchronous("DefaultValueArgs", "Value");
pub static FILTER_OPTIONS: Signature = asynchronous("FilterOptionsArgs", "Access");
pub static FILTER_BLOCKS: Signature = asynchronous("FilterOptionsArgs", "Option<Vec<String>>");
pub static FILTER_SELECT: Signature = asynchronous("SelectFilterOptionsArgs", "Vec<SelectOption>");
pub static SLUGIFY: Signature = asynchronous("SlugifyArgs", "Option<String>");
pub static ENDPOINT: Signature = asynchronous("Req", "Response");
pub static SCHEMA_CHANGE: Signature = synchronous("Option<&Value>", "Option<Value>", "None");
pub static SCHEMA_CHANGE_WITH: Signature = synchronous("&mut Refinement", "Option<Value>", "None");
pub static SCHEMA_REFINE: Signature = synchronous("&mut Refinement", "()", "()");
pub static SCHEMA_MESSAGE: Signature = synchronous("&Value", "Option<String>", "None");
pub static SCHEMA_TEST: Signature = synchronous("Option<&Value>", "bool", "false");
pub static LABEL: Signature = synchronous("I18n", "String", "String::new()");
pub static DB_NAME: Signature = synchronous("Option<String>", "String", "args.unwrap_or_default()");
pub static PLUGIN: Signature = asynchronous("Config", "Config");
pub static DOC_URL: Signature = asynchronous("DocUrlArgs", "Option<String>");
pub static URL: Signature = asynchronous("UrlArgs", "Option<String>");
pub static BASE_FILTER: Signature = asynchronous("BaseFilterArgs", "Option<Where>");
pub static HIDDEN: Signature = synchronous("HiddenArgs", "bool", "false");
pub static SELECT: Signature = synchronous("SelectArgs", "Option<Select>", "args.select");
pub static JSON_SCHEMA: Signature = synchronous("JsonSchemaArgs", "Value", "args.json_schema");
pub static HEADERS: Signature = synchronous("HeaderMap", "HeaderMap", "args");
pub static EXTERNAL_HEADERS: Signature =
    synchronous("ExternalHeadersArgs", "HeaderMap", "args.headers");
pub static THUMBNAIL: Signature = synchronous("Document", "Option<String>", "None");
pub static UPLOAD_HANDLER: Signature = asynchronous("UploadHandlerArgs", "Option<Response>");
pub static IMAGE_NAME: Signature = synchronous("ImageNameArgs", "String", "args.original_name");
pub static CAN_TRANSFORM: Signature = asynchronous("CanTransformArgs", "TransformPlan");
pub static TRANSFORM_FILE: Signature = asynchronous("TransformFileArgs", "TransformedFile");
pub static TRANSFORM_REQUEST: Signature =
    asynchronous("TransformRequestArgs", "TransformedRequest");
pub static TRANSFORM_VARIANT: Signature =
    asynchronous("TransformVariantArgs", "Option<TransformedVariant>");
pub static VALIDATE_TRANSFORM: Signature = asynchronous("TransformValidateArgs", "Validity");
pub static WITH_METADATA: Signature = asynchronous("WithMetadataArgs", "bool");
pub static AUTH_EMAIL: Signature = asynchronous("AuthEmailArgs", "String");
pub static STRATEGY: Signature = asynchronous("AuthStrategyArgs", "AuthStrategyResult");
pub static OVERRIDE_FIELD: Signature = synchronous("Field", "Field", "args");
pub static OVERRIDE_COLLECTION: Signature = synchronous("Collection", "Collection", "args");
pub static FILTER_LOCALES: Signature = asynchronous("FilterLocalesArgs", "Vec<LocaleConfig>");
pub static JOB_ACCESS: Signature = asynchronous("Req", "bool");
pub static SHOULD_RUN: Signature = asynchronous("Cms", "bool");
pub static AUTO_RUN: Signature = asynchronous("Cms", "Vec<AutoRunCron>");
pub static JOB_ORDER: Signature = asynchronous("RunJobs", "Sort");
pub static TASK: Signature = asynchronous("TaskArgs", "TaskOutput");
pub static TASK_CALLBACK: Signature = asynchronous("TaskCallbackArgs", "()");
pub static SHOULD_RESTORE: Signature = asynchronous("TaskCallbackArgs", "bool");
pub static WORKFLOW: Signature = asynchronous("WorkflowArgs", "()");
pub static CONCURRENCY: Signature = synchronous("ConcurrencyArgs", "String", "args.queue");
pub static AFTER_SCHEDULE: Signature = asynchronous("AfterScheduleArgs", "()");
pub static BEFORE_SCHEDULE: Signature = asynchronous("BeforeScheduleArgs", "ScheduleDecision");
pub static DASHBOARD: Signature = asynchronous("Req", "Vec<WidgetInstance>");
pub static FILTER_CONSTRAINTS: Signature =
    asynchronous("FilterConstraintsArgs", "Vec<SelectOption>");
static GRAPHQL_RULES: Signature =
    synchronous("GraphqlRuleArgs", "Vec<GraphqlRuleError>", "Vec::new()");
static POST_PROCESS: Signature = synchronous("PostProcessArgs", "String", "args.compiled_types");
static TYPES_SCHEMA: Signature = synchronous("TypesSchemaArgs", "Value", "args.json_schema");
pub static STARTED: Signature = Signature {
    args: "Cms",
    output: "()",
    fallback: Some("Ok(())"),
    can_throw: true,
    is_sync: false,
};

macro_rules! hooks {
    ($($name:ident($args:literal, $output:literal);)+) => {
        $(pub static $name: Signature = asynchronous($args, $output);)+
    };
}

hooks! {
    AFTER_CHANGE("AfterChangeArgs", "Option<Document>");
    AFTER_DELETE("AfterDeleteArgs", "Option<Document>");
    AFTER_ERROR("AfterErrorArgs", "Option<AfterErrorResult>");
    AFTER_FORGOT_PASSWORD("AfterForgotPasswordArgs", "()");
    LOGIN("LoginHookArgs", "Option<Document>");
    AFTER_LOGOUT("AfterLogoutArgs", "()");
    AFTER_ME("AfterMeArgs", "Option<MeResult>");
    AFTER_OPERATION("AfterOperationArgs", "Option<OperationResult>");
    READ_HOOK("ReadHookArgs", "Option<Document>");
    AFTER_REFRESH("AfterRefreshArgs", "()");
    BEFORE_CHANGE("BeforeChangeArgs", "Option<Document>");
    BEFORE_DELETE("BeforeDeleteArgs", "()");
    BEFORE_OPERATION("BeforeOperationArgs", "Option<OperationArgs>");
    BEFORE_VALIDATE("BeforeValidateArgs", "Option<Document>");
    ME("MeHookArgs", "Option<MeResult>");
    REFRESH("RefreshHookArgs", "Option<RefreshResult>");
    GLOBAL_AFTER_CHANGE("GlobalAfterChangeArgs", "Option<Document>");
    GLOBAL_BEFORE_VALIDATE("GlobalBeforeValidateArgs", "Option<Document>");
    GLOBAL_READ("GlobalReadHookArgs", "Option<Document>");
}

macro_rules! each {
    ($signature:ident) => {
        Each(&Function(&$signature))
    };
}

static LIVE_PREVIEW: Shape = Shape {
    name: "LivePreview",
    new: &[],
    props: &[
        prop(
            "breakpoints",
            "breakpoints",
            List(&Kind::Struct(&BREAKPOINT)),
        ),
        prop("collections", "collections", List(&Text)),
        prop("globals", "globals", List(&Text)),
        prop("openByDefault", "open_by_default", Bool),
        prop(
            "url",
            "url",
            Or(
                &Variant("PreviewUrl::Url", &Text),
                &Variant("PreviewUrl::Function", &Function(&URL)),
            ),
        ),
    ],
};

static BREAKPOINT: Shape = Shape {
    name: "Breakpoint",
    new: &[],
    props: &[
        prop("height", "height", Json),
        prop("label", "label", Text),
        prop("name", "name", Text),
        prop("width", "width", Json),
    ],
};

pub static COLLECTION_ADMIN: Shape = Shape {
    name: "CollectionAdmin",
    new: &[],
    props: &[
        prop("baseFilter", "base_filter", Function(&BASE_FILTER)),
        prop("baseListFilter", "base_list_filter", Function(&BASE_FILTER)),
        prop("components", "components", Document),
        prop("custom", "custom", Document),
        prop("defaultColumns", "default_columns", List(&Text)),
        prop("defaultDocumentLayout", "default_document_layout", Text),
        prop("description", "description", Label),
        prop("disableCopyToLocale", "disable_copy_to_locale", Bool),
        prop("enableRichTextLink", "enable_rich_text_link", Bool),
        prop(
            "enableRichTextRelationship",
            "enable_rich_text_relationship",
            Bool,
        ),
        prop("formatDocURL", "format_doc_url", Function(&DOC_URL)),
        prop("group", "group", Label),
        prop("groupBy", "group_by", Bool),
        prop(
            "hidden",
            "hidden",
            Or(&Bool, &Variant("Hidden::Function", &Function(&HIDDEN))),
        ),
        prop(
            "listSearchableFields",
            "list_searchable_fields",
            Kind::Texts,
        ),
        prop("livePreview", "live_preview", Kind::Shape(&LIVE_PREVIEW)),
        prop("meta", "meta", Document),
        prop("pagination", "pagination", Kind::Struct(&PAGINATION)),
        prop("preview", "preview", Function(&URL)),
        prop("useAsThumbnail", "use_as_thumbnail", Text),
        prop("useAsTitle", "use_as_title", Text),
    ],
};

static PAGINATION: Shape = Shape {
    name: "Pagination",
    new: &[],
    props: &[
        prop("defaultLimit", "default_limit", Int),
        prop("limits", "limits", List(&Int)),
    ],
};

static AUTHORSHIP: Shape = Shape {
    name: "Authorship",
    new: &[],
    props: &[
        prop("createdBy", "created_by", Bool),
        prop("updatedBy", "updated_by", Bool),
    ],
};

static LOCKS: Shape = Shape {
    name: "DocumentLocks",
    new: &[],
    props: &[prop("duration", "duration", Int)],
};

static GRAPHQL_COLLECTION: Shape = Shape {
    name: "GraphqlCollection",
    new: &[],
    props: &[
        prop("disableMutations", "disable_mutations", Bool),
        prop("disableQueries", "disable_queries", Bool),
        prop("pluralName", "plural_name", Maybe(&Text)),
        prop("singularName", "singular_name", Maybe(&Text)),
    ],
};

static TYPESCRIPT: Shape = Shape {
    name: "Typescript",
    new: &[],
    props: &[prop("interface", "interface", Maybe(&Text))],
};

static COMPOUND_INDEX: Shape = Shape {
    name: "CompoundIndex",
    new: &[],
    props: &[
        prop("fields", "fields", List(&Text)),
        prop("requireExists", "require_exists", List(&Text)),
        prop("unique", "unique", Bool),
    ],
};

static HIERARCHY: Shape = Shape {
    name: "Hierarchy",
    new: &[],
    props: &[
        prop("admin", "admin", Kind::Struct(&HIERARCHY_ADMIN)),
        prop("allowHasMany", "allow_has_many", Bool),
        prop(
            "collectionSpecific",
            "collection_specific",
            Toggle(&Kind::Struct(&COLLECTION_SPECIFIC)),
        ),
        prop("parentFieldName", "parent_field_name", Text),
        prop("slugField", "slug_field", Text),
        prop("slugPathFieldName", "slug_path_field_name", Text),
        prop("titlePathFieldName", "title_path_field_name", Text),
    ],
};

static HIERARCHY_ADMIN: Shape = Shape {
    name: "HierarchyAdmin",
    new: &[],
    props: &[
        prop("injectSidebarTab", "inject_sidebar_tab", Maybe(&Bool)),
        prop("treeLimit", "tree_limit", Maybe(&Int)),
        prop("useHeaderButton", "use_header_button", Maybe(&Bool)),
    ],
};

static COLLECTION_SPECIFIC: Shape = Shape {
    name: "CollectionSpecific",
    new: &[],
    props: &[prop("fieldName", "field_name", Maybe(&Text))],
};

static DRAFTS: Shape = Shape {
    name: "Drafts",
    new: &[],
    props: &[
        prop("autosave", "autosave", Toggle(&Kind::Struct(&AUTOSAVE))),
        prop("localizeStatus", "localize_status", Bool),
        prop(
            "schedulePublish",
            "schedule_publish",
            Toggle(&Kind::Struct(&SCHEDULE_PUBLISH)),
        ),
        prop("validate", "validate", Bool),
    ],
};

static AUTOSAVE: Shape = Shape {
    name: "Autosave",
    new: &[],
    props: &[
        prop("interval", "interval", Maybe(&Int)),
        prop("showSaveDraftButton", "show_save_draft_button", Bool),
    ],
};

static SCHEDULE_PUBLISH: Shape = Shape {
    name: "SchedulePublish",
    new: &[],
    props: &[
        prop("timeFormat", "time_format", Maybe(&Text)),
        prop("timeIntervals", "time_intervals", Maybe(&Int)),
    ],
};

static COLLECTION_VERSIONS: Shape = Shape {
    name: "CollectionVersions",
    new: &[],
    props: &[
        prop("drafts", "drafts", Toggle(&Kind::Shape(&DRAFTS))),
        prop("maxPerDoc", "max_per_doc", Int),
    ],
};

static GLOBAL_VERSIONS: Shape = Shape {
    name: "GlobalVersions",
    new: &[],
    props: &[
        prop("drafts", "drafts", Toggle(&Kind::Shape(&DRAFTS))),
        prop("max", "max", Int),
    ],
};

static AUTH: Shape = Shape {
    name: "Auth",
    new: &[],
    props: &[
        prop("cookies", "cookies", Kind::Struct(&COOKIES)),
        prop("depth", "depth", Int),
        prop(
            "disableLocalStrategy",
            "disable_local_strategy",
            Toggle(&Kind::Struct(&NO_LOCAL_STRATEGY)),
        ),
        prop(
            "forgotPassword",
            "forgot_password",
            Kind::Shape(&FORGOT_PASSWORD),
        ),
        prop("lockTime", "lock_time", Int),
        prop(
            "loginWithUsername",
            "login_with_username",
            Toggle(&Kind::Struct(&USERNAME)),
        ),
        prop("maxLoginAttempts", "max_login_attempts", Int),
        prop(
            "refreshTokens",
            "refresh_tokens",
            Toggle(&Kind::Struct(&REFRESH_TOKENS)),
        ),
        prop(
            "removeTokenFromResponses",
            "remove_token_from_responses",
            Bool,
        ),
        prop(
            "strategies",
            "strategies",
            List(&Kind::Struct(&AUTH_STRATEGY)),
        ),
        prop("tokenExpiration", "token_expiration", Int),
        prop("useAPIKey", "use_api_key", Toggle(&Kind::Struct(&API_KEYS))),
        prop("useSessions", "use_sessions", Bool),
        prop("verify", "verify", Toggle(&Kind::Shape(&VERIFY))),
    ],
};

static COOKIES: Shape = Shape {
    name: "AuthCookies",
    new: &[],
    props: &[
        prop("domain", "domain", Maybe(&Text)),
        prop(
            "sameSite",
            "same_site",
            Kind::Enumeration(
                "SameSite",
                &[("Lax", "Lax"), ("None", "None"), ("Strict", "Strict")],
            ),
        ),
        prop("secure", "secure", Bool),
    ],
};

static NO_LOCAL_STRATEGY: Shape = Shape {
    name: "DisabledLocalStrategy",
    new: &[],
    props: &[
        prop("enableFields", "enable_fields", Bool),
        prop("optionalPassword", "optional_password", Bool),
    ],
};

static FORGOT_PASSWORD: Shape = Shape {
    name: "ForgotPasswordOptions",
    new: &[],
    props: &[
        prop("expiration", "expiration", Int),
        prop(
            "generateEmailHTML",
            "generate_email_html",
            Function(&AUTH_EMAIL),
        ),
        prop(
            "generateEmailSubject",
            "generate_email_subject",
            Function(&AUTH_EMAIL),
        ),
        prop("minRequestInterval", "min_request_interval", Int),
    ],
};

static VERIFY: Shape = Shape {
    name: "VerifyOptions",
    new: &[],
    props: &[
        prop(
            "generateEmailHTML",
            "generate_email_html",
            Function(&AUTH_EMAIL),
        ),
        prop(
            "generateEmailSubject",
            "generate_email_subject",
            Function(&AUTH_EMAIL),
        ),
    ],
};

static USERNAME: Shape = Shape {
    name: "LoginWithUsername",
    new: &[],
    props: &[
        prop("allowEmailLogin", "allow_email_login", Bool),
        prop("requireEmail", "require_email", Bool),
        prop("requireUsername", "require_username", Bool),
    ],
};

static REFRESH_TOKENS: Shape = Shape {
    name: "RefreshTokens",
    new: &[],
    props: &[prop("expiration", "expiration", Int)],
};

static API_KEYS: Shape = Shape {
    name: "ApiKeys",
    new: &[],
    props: &[prop("reveal", "reveal", Bool)],
};

static AUTH_STRATEGY: Shape = Shape {
    name: "AuthStrategy",
    new: &[],
    props: &[
        prop("name", "name", Text),
        prop("authenticate", "authenticate", Function(&STRATEGY)),
    ],
};

pub static UPLOAD: Shape = Shape {
    name: "Upload",
    new: &[],
    props: &[
        prop("adapter", "adapter", Text),
        prop("admin", "admin", Document),
        prop(
            "adminThumbnail",
            "admin_thumbnail",
            Or(
                &Text,
                &Variant("AdminThumbnail::Function", &Function(&THUMBNAIL)),
            ),
        ),
        prop(
            "allowRestrictedFileTypes",
            "allow_restricted_file_types",
            Bool,
        ),
        prop("bulkUpload", "bulk_upload", Bool),
        prop("cacheTags", "cache_tags", Bool),
        prop("crop", "crop", Bool),
        prop("disableLocalStorage", "disable_local_storage", Bool),
        prop("displayPreview", "display_preview", Bool),
        prop(
            "externalFileHeaderFilter",
            "external_file_header_filter",
            Function(&EXTERNAL_HEADERS),
        ),
        prop(
            "filenameCompoundIndex",
            "filename_compound_index",
            List(&Text),
        ),
        prop("filesRequiredOnCreate", "files_required_on_create", Bool),
        prop("focalPoint", "focal_point", Bool),
        prop("handlers", "handlers", List(&Function(&UPLOAD_HANDLER))),
        prop("hideFileInputOnCreate", "hide_file_input_on_create", Bool),
        prop("hideRemoveFile", "hide_remove_file", Bool),
        prop("mimeTypes", "mime_types", List(&Text)),
        prop(
            "modifyResponseHeaders",
            "modify_response_headers",
            Function(&HEADERS),
        ),
        prop("pasteURL", "paste_url", Toggle(&Kind::Struct(&PASTE_URL))),
        prop(
            "skipSafeFetch",
            "skip_safe_fetch",
            Toggle(&List(&Kind::Struct(&ALLOWED_URL))),
        ),
        prop("staticDir", "static_dir", Kind::Path),
        prop("transfer", "transfer", Document),
        prop("variants", "variants", List(&Kind::Shape(&IMAGE_SIZE))),
    ],
};

static PASTE_URL: Shape = Shape {
    name: "PasteUrl",
    new: &[],
    props: &[prop(
        "allowList",
        "allow_list",
        List(&Kind::Struct(&ALLOWED_URL)),
    )],
};

static ALLOWED_URL: Shape = Shape {
    name: "AllowedUrl",
    new: &[],
    props: &[
        prop("hostname", "hostname", Text),
        prop("pathname", "pathname", Maybe(&Text)),
        prop("port", "port", Maybe(&Text)),
        prop("protocol", "protocol", Maybe(&Text)),
        prop("search", "search", Maybe(&Text)),
    ],
};

static IMAGE_SIZE: Shape = Shape {
    name: "ImageSize",
    new: &[("name", Text)],
    props: &[
        prop("admin", "admin", Document),
        prop("crop", "crop", Text),
        prop("formatOptions", "format_options", Document),
        prop(
            "generateImageName",
            "generate_image_name",
            Function(&IMAGE_NAME),
        ),
        prop("height", "height", Int),
        prop("position", "position", Text),
        prop("trimOptions", "trim_options", Json),
        prop("width", "width", Int),
        prop("withoutEnlargement", "without_enlargement", Bool),
        prop("*", "other", Document),
    ],
};

static COLLECTION: &[Prop] = &[
    prop(
        "access",
        "",
        Group(&[
            prop("admin", "admin_access", Function(&ADMIN_ACCESS)),
            prop("create", "create_access", Function(&ACCESS)),
            prop("delete", "delete_access", Function(&ACCESS)),
            prop("read", "read_access", Function(&ACCESS)),
            prop("readVersions", "read_versions_access", Function(&ACCESS)),
            prop("unlock", "unlock_access", Function(&ACCESS)),
            prop("update", "update_access", Function(&ACCESS)),
            prop("validate", "validate_access", Function(&ACCESS)),
        ]),
    ),
    prop("admin", "admin", Kind::Shape(&COLLECTION_ADMIN)),
    prop("auth", "auth", Toggle(&Kind::Shape(&AUTH))),
    prop(
        "authorship",
        "authorship",
        Toggle(&Kind::Struct(&AUTHORSHIP)),
    ),
    prop("custom", "custom", Document),
    prop("dbName", "db_name", Kind::DbName),
    prop("defaultPopulate", "default_populate", Kind::Select),
    prop("defaultSort", "default_sort", Sort),
    prop("disableBulkDelete", "disable_bulk_delete", Bool),
    prop("disableBulkEdit", "disable_bulk_edit", Bool),
    prop("disableDuplicate", "disable_duplicate", Bool),
    prop("enableQueryPresets", "enable_query_presets", Bool),
    prop("endpoints", "endpoint", Kind::Endpoints),
    prop("fields", "field", Each(&Kind::Field)),
    prop("folders", "folders", Toggle(&Kind::Shape(&HIERARCHY))),
    prop("generateFrontendURL", "frontend_url", Function(&URL)),
    prop(
        "graphQL",
        "graphql",
        Toggle(&Kind::Struct(&GRAPHQL_COLLECTION)),
    ),
    prop("hierarchy", "hierarchy", Toggle(&Kind::Shape(&HIERARCHY))),
    prop(
        "hooks",
        "",
        Group(&[
            prop("afterChange", "after_change", each!(AFTER_CHANGE)),
            prop("afterDelete", "after_delete", each!(AFTER_DELETE)),
            prop("afterError", "after_error", each!(AFTER_ERROR)),
            prop(
                "afterForgotPassword",
                "after_forgot_password",
                each!(AFTER_FORGOT_PASSWORD),
            ),
            prop("afterLogin", "after_login", each!(LOGIN)),
            prop("afterLogout", "after_logout", each!(AFTER_LOGOUT)),
            prop("afterMe", "after_me", each!(AFTER_ME)),
            prop("afterOperation", "after_operation", each!(AFTER_OPERATION)),
            prop("afterRead", "after_read", each!(READ_HOOK)),
            prop("afterRefresh", "after_refresh", each!(AFTER_REFRESH)),
            prop("beforeChange", "before_change", each!(BEFORE_CHANGE)),
            prop("beforeDelete", "before_delete", each!(BEFORE_DELETE)),
            prop("beforeLogin", "before_login", each!(LOGIN)),
            prop(
                "beforeOperation",
                "before_operation",
                each!(BEFORE_OPERATION),
            ),
            prop("beforeRead", "before_read", each!(READ_HOOK)),
            prop("beforeValidate", "before_validate", each!(BEFORE_VALIDATE)),
            prop("me", "me", each!(ME)),
            prop("refresh", "refresh", each!(REFRESH)),
        ]),
    ),
    prop("indexes", "index", Each(&Kind::Shape(&COMPOUND_INDEX))),
    prop("labels", "labels", Labels),
    prop("llmInstructions", "llm_instructions", Text),
    prop(
        "lockDocuments",
        "lock_documents",
        Toggle(&Kind::Struct(&LOCKS)),
    ),
    prop("orderable", "orderable", Bool),
    prop("select", "select", Function(&SELECT)),
    prop("tags", "tags", Toggle(&Kind::Shape(&HIERARCHY))),
    prop("timestamps", "timestamps", Bool),
    prop("trash", "trash", Bool),
    prop("typescript", "typescript", Kind::Struct(&TYPESCRIPT)),
    prop("upload", "upload", Toggle(&Kind::Shape(&UPLOAD))),
    prop(
        "versions",
        "versions",
        Toggle(&Kind::Shape(&COLLECTION_VERSIONS)),
    ),
];

static GLOBAL_ADMIN: Shape = Shape {
    name: "GlobalAdmin",
    new: &[],
    props: &[
        prop("components", "components", Document),
        prop("custom", "custom", Document),
        prop("description", "description", Label),
        prop("group", "group", Label),
        prop(
            "hidden",
            "hidden",
            Or(&Bool, &Variant("Hidden::Function", &Function(&HIDDEN))),
        ),
        prop("livePreview", "live_preview", Kind::Shape(&LIVE_PREVIEW)),
        prop("meta", "meta", Document),
        prop("preview", "preview", Function(&URL)),
    ],
};

static GRAPHQL_GLOBAL: Shape = Shape {
    name: "GraphqlGlobal",
    new: &[],
    props: &[
        prop("disableMutations", "disable_mutations", Bool),
        prop("disableQueries", "disable_queries", Bool),
        prop("name", "name", Maybe(&Text)),
    ],
};

static GLOBAL: &[Prop] = &[
    prop(
        "access",
        "",
        Group(&[
            prop("read", "read_access", Function(&ACCESS)),
            prop("readVersions", "read_versions_access", Function(&ACCESS)),
            prop("update", "update_access", Function(&ACCESS)),
            prop("validate", "validate_access", Function(&ACCESS)),
        ]),
    ),
    prop("admin", "admin", Kind::Shape(&GLOBAL_ADMIN)),
    prop(
        "authorship",
        "authorship",
        Toggle(&Kind::Struct(&AUTHORSHIP)),
    ),
    prop("custom", "custom", Document),
    prop("dbName", "db_name", Kind::DbName),
    prop("endpoints", "endpoint", Kind::Endpoints),
    prop("fields", "field", Each(&Kind::Field)),
    prop("generateFrontendURL", "frontend_url", Function(&URL)),
    prop("graphQL", "graphql", Toggle(&Kind::Struct(&GRAPHQL_GLOBAL))),
    prop(
        "hooks",
        "",
        Group(&[
            prop("afterChange", "after_change", each!(GLOBAL_AFTER_CHANGE)),
            prop("afterRead", "after_read", each!(GLOBAL_READ)),
            prop(
                "beforeChange",
                "before_change",
                each!(GLOBAL_BEFORE_VALIDATE),
            ),
            prop(
                "beforeOperation",
                "before_operation",
                each!(BEFORE_OPERATION),
            ),
            prop("beforeRead", "before_read", each!(GLOBAL_READ)),
            prop(
                "beforeValidate",
                "before_validate",
                each!(GLOBAL_BEFORE_VALIDATE),
            ),
        ]),
    ),
    prop("label", "label", Label),
    prop("llmInstructions", "llm_instructions", Text),
    prop(
        "lockDocuments",
        "lock_documents",
        Toggle(&Kind::Struct(&LOCKS)),
    ),
    prop("select", "select", Function(&SELECT)),
    prop("typescript", "typescript", Kind::Struct(&TYPESCRIPT)),
    prop(
        "versions",
        "versions",
        Toggle(&Kind::Shape(&GLOBAL_VERSIONS)),
    ),
];

static BLOCK_ADMIN: Shape = Shape {
    name: "BlockAdmin",
    new: &[],
    props: &[
        prop("components", "components", Kind::Map(&Component)),
        prop("custom", "custom", Document),
        prop("disableBlockName", "disable_block_name", Bool),
        prop("group", "group", Label),
        prop("images", "images", Document),
        prop("jsx", "jsx", Component),
    ],
};

static GRAPHQL_BLOCK: Shape = Shape {
    name: "GraphqlBlock",
    new: &[],
    props: &[prop("singularName", "singular_name", Maybe(&Text))],
};

static BLOCK: &[Prop] = &[
    prop("admin", "admin", Kind::Shape(&BLOCK_ADMIN)),
    prop("custom", "custom", Document),
    prop("dbName", "db_name", Kind::DbName),
    prop("fields", "field", Each(&Kind::Field)),
    prop("graphQL", "graphql", Kind::Struct(&GRAPHQL_BLOCK)),
    prop("imageAltText", "image_alt_text", Text),
    prop("imageURL", "image_url", Text),
    prop("interfaceName", "interface_name", Text),
    prop("jsx", "jsx", Kind::Jsx),
    prop("labels", "labels", Labels),
];

static FIELD_COMPONENTS: Shape = Shape {
    name: "FieldComponents",
    new: &[],
    props: &[
        prop("Cell", "cell", Maybe(&Component)),
        prop("Description", "description", Maybe(&Component)),
        prop("Diff", "diff", Maybe(&Component)),
        prop("Error", "error", Maybe(&Component)),
        prop("Field", "field", Maybe(&Component)),
        prop("Filter", "filter", Maybe(&Component)),
        prop("Label", "label", Maybe(&Component)),
        prop("RowLabel", "row_label", Maybe(&Component)),
        prop("afterInput", "after_input", Components),
        prop("beforeInput", "before_input", Components),
        prop("*", "other", Kind::Map(&Component)),
    ],
};

static DISABLED_IN: Shape = Shape {
    name: "DisabledIn",
    new: &[],
    props: &[
        prop("bulkEdit", "bulk_edit", Maybe(&Bool)),
        prop("column", "column", Maybe(&Bool)),
        prop("field", "field", Maybe(&Bool)),
        prop("filter", "filter", Maybe(&Bool)),
        prop("groupBy", "group_by", Maybe(&Bool)),
    ],
};

pub static FIELD_ADMIN: Shape = Shape {
    name: "FieldAdmin",
    new: &[],
    props: &[
        prop("allowCreate", "allow_create", Bool),
        prop("allowEdit", "allow_edit", Bool),
        prop("appearance", "appearance", Text),
        prop("autoComplete", "auto_complete", Text),
        prop("className", "class_name", Text),
        prop("components", "components", Kind::Struct(&FIELD_COMPONENTS)),
        prop("condition", "condition", Function(&CONDITION)),
        prop("custom", "custom", Document),
        prop("date", "date", Document),
        prop("defaultColumns", "default_columns", List(&Text)),
        prop("description", "description", Label),
        prop("disableRowTypes", "disable_row_types", Bool),
        prop("disabled", "disabled", Toggle(&Kind::Struct(&DISABLED_IN))),
        prop("editorOptions", "editor_options", Document),
        prop("editorProps", "editor_props", Document),
        prop("hidden", "hidden", Bool),
        prop("hideGutter", "hide_gutter", Bool),
        prop("initCollapsed", "init_collapsed", Bool),
        prop("isClearable", "is_clearable", Bool),
        prop("isSortable", "is_sortable", Bool),
        prop("language", "language", Text),
        prop("layout", "layout", Text),
        prop("maxHeight", "max_height", Float),
        prop("placeholder", "placeholder", Label),
        prop(
            "position",
            "position",
            Kind::Enumeration("Position", &[("sidebar", "Sidebar"), ("main", "Main")]),
        ),
        prop("readOnly", "read_only", Bool),
        prop("rows", "rows", Float),
        prop("rtl", "rtl", Bool),
        prop("sortOptions", "sort_options", Json),
        prop("step", "step", Float),
        prop("style", "style", Document),
        prop("width", "width", Text),
    ],
};

static FIELD_ACCESS_GROUP: Shape = Shape {
    name: "FieldAccess",
    new: &[],
    props: &[
        prop("create", "create", Maybe(&Function(&FIELD_ACCESS))),
        prop("read", "read", Maybe(&Function(&FIELD_ACCESS))),
        prop("update", "update", Maybe(&Function(&FIELD_ACCESS))),
        prop("validate", "validate", Maybe(&Function(&FIELD_ACCESS))),
    ],
};

pub static JSON_SCHEMA_OPTIONS: Shape = Shape {
    name: "JsonSchema",
    new: &[],
    props: &[
        prop("fileMatch", "file_match", List(&Text)),
        prop("schema", "schema", Maybe(&Json)),
        prop("uri", "uri", Text),
    ],
};

pub static TIMEZONE: Shape = Shape {
    name: "TimezoneConfig",
    new: &[],
    props: &[
        prop("defaultTimezone", "default_timezone", Text),
        prop("override", "override_field", Function(&OVERRIDE_FIELD)),
        prop("required", "required", Bool),
        prop(
            "supportedTimezones",
            "supported_timezones",
            List(&Kind::Struct(&TIMEZONE_OPTION)),
        ),
    ],
};

static TIMEZONE_OPTION: Shape = Shape {
    name: "TimezoneOption",
    new: &[],
    props: &[prop("label", "label", Text), prop("value", "value", Text)],
};

static GRAPHQL_FIELD: Shape = Shape {
    name: "GraphqlField",
    new: &[],
    props: &[prop("complexity", "complexity", Maybe(&Int))],
};

pub static FIELD: &[Prop] = &[
    prop(
        "access",
        "",
        Group(&[
            prop("create", "create_access", Function(&FIELD_ACCESS)),
            prop("read", "read_access", Function(&FIELD_ACCESS)),
            prop("update", "update_access", Function(&FIELD_ACCESS)),
            prop("validate", "validate_access", Function(&FIELD_ACCESS)),
        ]),
    ),
    prop("admin", "admin", Kind::Shape(&FIELD_ADMIN)),
    prop("blocks", "block", Each(&Kind::Block)),
    prop("custom", "custom", Kind::Custom),
    prop("dbName", "db_name", Kind::DbName),
    prop("defaultLimit", "default_limit", Int),
    prop("defaultSort", "default_sort", Sort),
    prop("defaultValue", "default_value", Kind::DefaultValue),
    prop("description", "description", Label),
    prop("disableDuplicate", "disable_duplicate", Flag),
    prop("editor", "editor", Kind::Editor),
    prop("displayPreview", "display_preview", Bool),
    prop("enumName", "enum_name", Kind::DbName),
    prop("fields", "field", Each(&Kind::Field)),
    prop("filterOptions", "filter_options", Kind::FilterOptions),
    prop("graphQL", "graphql", Kind::Struct(&GRAPHQL_FIELD)),
    prop("hasMany", "has_many", Bool),
    prop("hidden", "hidden", Flag),
    prop(
        "hooks",
        "",
        Group(&[
            prop("afterChange", "after_change", each!(FIELD_HOOK)),
            prop("afterRead", "after_read", each!(FIELD_HOOK)),
            prop("beforeChange", "before_change", each!(FIELD_HOOK)),
            prop("beforeDuplicate", "before_duplicate", each!(FIELD_HOOK)),
            prop("beforeValidate", "before_validate", each!(FIELD_HOOK)),
        ]),
    ),
    prop("id", "id", Text),
    prop("index", "index", Flag),
    prop("interfaceName", "interface_name", Text),
    prop("jsonSchema", "json_schema", Kind::JsonSchema),
    prop("label", "label", Label),
    prop("labels", "labels", Labels),
    prop("localized", "localized", Flag),
    prop("max", "max", Float),
    prop("maxDepth", "max_depth", Int),
    prop("maxLength", "max_length", Int),
    prop("maxRows", "max_rows", Int),
    prop("min", "min", Float),
    prop("minLength", "min_length", Int),
    prop("minRows", "min_rows", Int),
    prop("orderable", "orderable", Bool),
    prop("required", "required", Flag),
    prop("saveToJWT", "", Kind::SaveToJwt),
    prop("slugify", "slugify", Function(&SLUGIFY)),
    prop("tabs", "tab", Each(&Kind::Field)),
    prop("timezone", "timezone", Kind::Timezone),
    prop("unique", "unique", Flag),
    prop("useAsSlug", "use_as_slug", Text),
    prop("validate", "validate", Function(&VALIDATE)),
    prop("virtual", "", Kind::Virtual),
    prop("where", "filter", Where),
];

static BASE_ACCESS: Shape = Shape {
    name: "BaseAccess",
    new: &[],
    props: &[
        prop(
            "collections",
            "collections",
            Kind::Shape(&COLLECTION_ACCESS),
        ),
        prop("globals", "globals", Kind::Shape(&GLOBAL_ACCESS)),
    ],
};

static COLLECTION_ACCESS: Shape = Shape {
    name: "CollectionAccess",
    new: &[],
    props: &[
        prop("admin", "admin", Function(&ADMIN_ACCESS)),
        prop("create", "create", Function(&ACCESS)),
        prop("delete", "delete", Function(&ACCESS)),
        prop("read", "read", Function(&ACCESS)),
        prop("readVersions", "read_versions", Function(&ACCESS)),
        prop("unlock", "unlock", Function(&ACCESS)),
        prop("update", "update", Function(&ACCESS)),
        prop("validate", "validate", Function(&ACCESS)),
    ],
};

static GLOBAL_ACCESS: Shape = Shape {
    name: "GlobalAccess",
    new: &[],
    props: &[
        prop("read", "read", Function(&ACCESS)),
        prop("readVersions", "read_versions", Function(&ACCESS)),
        prop("update", "update", Function(&ACCESS)),
        prop("validate", "validate", Function(&ACCESS)),
    ],
};

static AUTO_LOGIN: Shape = Shape {
    name: "AutoLogin",
    new: &[],
    props: &[
        prop("email", "email", Maybe(&Text)),
        prop("password", "password", Maybe(&Text)),
        prop("prefillOnly", "prefill_only", Bool),
        prop("username", "username", Maybe(&Text)),
    ],
};

static ADMIN_ROUTES: Shape = Shape {
    name: "AdminRoutes",
    new: &[],
    props: &[
        prop("account", "account", Text),
        prop("createFirstUser", "create_first_user", Text),
        prop("forgot", "forgot", Text),
        prop("inactivity", "inactivity", Text),
        prop("login", "login", Text),
        prop("logout", "logout", Text),
        prop("reset", "reset", Text),
        prop("unauthorized", "unauthorized", Text),
    ],
};

static ADMIN_META: Shape = Shape {
    name: "AdminMeta",
    new: &[],
    props: &[
        prop("defaultOGImageType", "default_og_image_type", Text),
        prop("robots", "robots", Json),
        prop("titleSuffix", "title_suffix", Text),
        prop("*", "other", Document),
    ],
};

static ADMIN_TIMEZONES: Shape = Shape {
    name: "AdminTimezones",
    new: &[],
    props: &[
        prop("defaultTimezone", "default_timezone", Maybe(&Text)),
        prop(
            "supportedTimezones",
            "supported_timezones",
            List(&Kind::Struct(&TIMEZONE_OPTION)),
        ),
    ],
};

static WIDGET_INSTANCE: Shape = Shape {
    name: "WidgetInstance",
    new: &[],
    props: &[
        prop("data", "data", Maybe(&Document)),
        prop("widgetSlug", "widget_slug", Text),
        prop("width", "width", WIDTH),
    ],
};

const WIDTH: Kind = Kind::Enumeration(
    "WidgetWidth",
    &[
        ("x-small", "XSmall"),
        ("small", "Small"),
        ("medium", "Medium"),
        ("large", "Large"),
        ("x-large", "XLarge"),
        ("full", "Full"),
    ],
);

static WIDGET: Shape = Shape {
    name: "Widget",
    new: &[("slug", Text), ("Component", Component)],
    props: &[
        prop("fields", "fields", List(&Kind::Field)),
        prop("label", "label", Label),
        prop("maxWidth", "max_width", WIDTH),
        prop("minWidth", "min_width", WIDTH),
    ],
};

static DASHBOARD_CONFIG: Shape = Shape {
    name: "Dashboard",
    new: &[],
    props: &[
        prop(
            "defaultLayout",
            "default_layout",
            Or(
                &Variant(
                    "DashboardLayout::Fixed",
                    &List(&Kind::Struct(&WIDGET_INSTANCE)),
                ),
                &Variant("DashboardLayout::Function", &Function(&DASHBOARD)),
            ),
        ),
        prop("widgets", "widgets", List(&Kind::Shape(&WIDGET))),
    ],
};

static ADMIN: Shape = Shape {
    name: "AdminConfig",
    new: &[],
    props: &[
        prop(
            "autoLogin",
            "auto_login",
            Toggle(&Kind::Struct(&AUTO_LOGIN)),
        ),
        prop("autoRefresh", "auto_refresh", Bool),
        prop("components", "components", Document),
        prop("constrainWidth", "constrain_width", Bool),
        prop("custom", "custom", Document),
        prop("dashboard", "dashboard", Kind::Shape(&DASHBOARD_CONFIG)),
        prop("dateFormat", "date_format", Text),
        prop("dependencies", "dependencies", Document),
        prop("disable", "disable", Bool),
        prop("importMap", "", Skip),
        prop("livePreview", "live_preview", Kind::Shape(&LIVE_PREVIEW)),
        prop("meta", "meta", Kind::Shape(&ADMIN_META)),
        prop("routes", "routes", Kind::Struct(&ADMIN_ROUTES)),
        prop(
            "theme",
            "theme",
            Kind::Enumeration(
                "Theme",
                &[("all", "All"), ("dark", "Dark"), ("light", "Light")],
            ),
        ),
        prop("timezones", "timezones", Kind::Struct(&ADMIN_TIMEZONES)),
        prop("toast", "toast", Document),
        prop("user", "user", Text),
    ],
};

static ROUTES: Shape = Shape {
    name: "Routes",
    new: &[],
    props: &[
        prop("admin", "admin", Text),
        prop("api", "api", Text),
        prop("graphQL", "graphql", Text),
        prop("graphQLPlayground", "graphql_playground", Text),
    ],
};

static GRAPHQL: Shape = Shape {
    name: "GraphqlConfig",
    new: &[],
    props: &[
        prop("disable", "disable", Bool),
        prop(
            "disableIntrospectionInProduction",
            "disable_introspection_in_production",
            Bool,
        ),
        prop(
            "disablePlaygroundInProduction",
            "disable_playground_in_production",
            Bool,
        ),
        prop("maxComplexity", "max_complexity", Int),
        prop("schemaOutputFile", "schema_output_file", Kind::Path),
        prop(
            "validationRules",
            "validation_rules",
            Function(&GRAPHQL_RULES),
        ),
    ],
};

static JOBS: Shape = Shape {
    name: "Jobs",
    new: &[],
    props: &[
        prop("access", "access", Kind::Shape(&JOBS_ACCESS)),
        prop(
            "autoRun",
            "auto_run",
            Or(
                &Variant("AutoRun::Crons", &List(&Kind::Shape(&CRON))),
                &Variant("AutoRun::Function", &Function(&AUTO_RUN)),
            ),
        ),
        prop("deleteJobOnComplete", "delete_job_on_complete", Bool),
        prop(
            "jobsCollectionOverrides",
            "jobs_collection_overrides",
            Kind::Changes(Change::Override("payload-jobs")),
        ),
        prop("processingLease", "processing_lease", Kind::Struct(&LEASE)),
        prop("processingOrder", "processing_order", Kind::ProcessingOrder),
        prop("shouldAutoRun", "should_auto_run", Function(&SHOULD_RUN)),
        prop("tasks", "tasks", List(&Kind::Shape(&TASK_CONFIG))),
        prop(
            "workflows",
            "workflows",
            List(&Kind::Shape(&WORKFLOW_CONFIG)),
        ),
    ],
};

static JOBS_ACCESS: Shape = Shape {
    name: "JobAccess",
    new: &[],
    props: &[
        prop("cancel", "cancel", Function(&JOB_ACCESS)),
        prop("queue", "queue", Function(&JOB_ACCESS)),
        prop("run", "run", Function(&JOB_ACCESS)),
    ],
};

static LEASE: Shape = Shape {
    name: "ProcessingLease",
    new: &[],
    props: &[
        prop("duration", "duration", Int),
        prop("safetyBuffer", "safety_buffer", Int),
    ],
};

static CRON: Shape = Shape {
    name: "AutoRunCron",
    new: &[],
    props: &[
        prop("allQueues", "all_queues", Bool),
        prop("cron", "cron", Text),
        prop("disableScheduling", "disable_scheduling", Bool),
        prop("limit", "limit", Int),
        prop("queue", "queue", Text),
        prop("silent", "silent", Json),
    ],
};

static RETRIES: Shape = Shape {
    name: "Retries",
    new: &[],
    props: &[
        prop("attempts", "attempts", Int),
        prop("backoff", "backoff", Kind::Struct(&BACKOFF)),
        prop(
            "shouldRestore",
            "should_restore",
            Or(
                &Variant("ShouldRestore::Always", &Bool),
                &Variant("ShouldRestore::Function", &Function(&SHOULD_RESTORE)),
            ),
        ),
    ],
};

static BACKOFF: Shape = Shape {
    name: "Backoff",
    new: &[],
    props: &[
        prop("delay", "delay", Maybe(&Int)),
        prop(
            "type",
            "kind",
            Kind::Enumeration(
                "BackoffKind",
                &[("exponential", "Exponential"), ("fixed", "Fixed")],
            ),
        ),
    ],
};

static SCHEDULE: Shape = Shape {
    name: "Schedule",
    new: &[("cron", Text), ("queue", Text)],
    props: &[prop(
        "hooks",
        "",
        Group(&[
            prop("afterSchedule", "after_schedule", Function(&AFTER_SCHEDULE)),
            prop(
                "beforeSchedule",
                "before_schedule",
                Function(&BEFORE_SCHEDULE),
            ),
        ]),
    )],
};

static TASK_CONFIG: Shape = Shape {
    name: "Task",
    new: &[("slug", Text)],
    props: &[
        prop("concurrency", "concurrency", Kind::Concurrency),
        prop("handler", "handler", Kind::Handler(&TASK)),
        prop("inputSchema", "input_schema", List(&Kind::Field)),
        prop("interfaceName", "interface_name", Text),
        prop("label", "label", Text),
        prop("onFail", "on_fail", Function(&TASK_CALLBACK)),
        prop("onSuccess", "on_success", Function(&TASK_CALLBACK)),
        prop("outputSchema", "output_schema", List(&Kind::Field)),
        prop("retries", "retries", Or(&Int, &Kind::Shape(&RETRIES))),
        prop("schedule", "schedule", List(&Kind::Shape(&SCHEDULE))),
    ],
};

static WORKFLOW_CONFIG: Shape = Shape {
    name: "Workflow",
    new: &[("slug", Text)],
    props: &[
        prop("concurrency", "concurrency", Kind::Concurrency),
        prop("handler", "handler", Kind::Handler(&WORKFLOW)),
        prop("inputSchema", "input_schema", List(&Kind::Field)),
        prop("interfaceName", "interface_name", Text),
        prop("label", "label", Text),
        prop("queue", "queue", Text),
        prop("retries", "retries", Or(&Int, &Kind::Shape(&RETRIES))),
        prop("schedule", "schedule", List(&Kind::Shape(&SCHEDULE))),
    ],
};

static I18N: Shape = Shape {
    name: "I18nOptions",
    new: &[],
    props: &[
        prop("fallbackLanguage", "fallback_language", Text),
        prop("supportedLanguages", "supported_languages", Kind::Languages),
        prop("translations", "translations", Kind::Map(&Document)),
    ],
};

static LLM: Shape = Shape {
    name: "LlmInstructions",
    new: &[],
    props: &[
        prop("access", "access", Maybe(&Function(&ACCESS))),
        prop("editor", "editor", Kind::Editor),
    ],
};

static LOCALIZATION: Shape = Shape {
    name: "Localization",
    new: &[("locales", List(&Kind::Locale)), ("defaultLocale", Text)],
    props: &[
        prop("defaultLocalePublishOption", "", Skip),
        prop("fallback", "fallback", Bool),
        prop(
            "filterAvailableLocales",
            "filter_available_locales",
            Function(&FILTER_LOCALES),
        ),
    ],
};

static QUERY_PRESETS: Shape = Shape {
    name: "QueryPresets",
    new: &[],
    props: &[
        prop("access", "access", Kind::Struct(&PRESET_ACCESS)),
        prop(
            "constraints",
            "constraints",
            Kind::Struct(&PRESET_CONSTRAINTS),
        ),
        prop(
            "filterConstraints",
            "filter_constraints",
            Maybe(&Function(&FILTER_CONSTRAINTS)),
        ),
        prop("labels", "labels", Maybe(&Labels)),
    ],
};

static PRESET_ACCESS: Shape = Shape {
    name: "QueryPresetAccess",
    new: &[],
    props: &[
        prop("create", "create", Maybe(&Function(&ACCESS))),
        prop("delete", "delete", Maybe(&Function(&ACCESS))),
        prop("read", "read", Maybe(&Function(&ACCESS))),
        prop("update", "update", Maybe(&Function(&ACCESS))),
    ],
};

static PRESET_CONSTRAINTS: Shape = Shape {
    name: "QueryPresetConstraints",
    new: &[],
    props: &[
        prop("create", "create", List(&Kind::Struct(&PRESET_CONSTRAINT))),
        prop("delete", "delete", List(&Kind::Struct(&PRESET_CONSTRAINT))),
        prop("read", "read", List(&Kind::Struct(&PRESET_CONSTRAINT))),
        prop("update", "update", List(&Kind::Struct(&PRESET_CONSTRAINT))),
    ],
};

static PRESET_CONSTRAINT: Shape = Shape {
    name: "QueryPresetConstraint",
    new: &[],
    props: &[
        prop("access", "access", Function(&ACCESS)),
        prop("fields", "fields", List(&Kind::Field)),
        prop("label", "label", Text),
        prop("value", "value", Text),
    ],
};

static TYPESCRIPT_CONFIG: Shape = Shape {
    name: "TypescriptConfig",
    new: &[],
    props: &[
        prop("autoGenerate", "auto_generate", Bool),
        prop("declare", "declare", Toggle(&Kind::Struct(&DECLARE))),
        prop("generateInputTypes", "generate_input_types", Bool),
        prop("outputFile", "output_file", Kind::Path),
        prop(
            "postProcess",
            "post_process",
            List(&Function(&POST_PROCESS)),
        ),
        prop("schema", "schema", List(&Function(&TYPES_SCHEMA))),
        prop("strictDraftTypes", "strict_draft_types", Bool),
    ],
};

static DECLARE: Shape = Shape {
    name: "TypescriptDeclare",
    new: &[],
    props: &[prop("ignoreTSError", "ignore_ts_error", Bool)],
};

pub static UPLOAD_TRANSFORMER: Shape = Shape {
    name: "UploadTransformer",
    new: &[("slug", Text)],
    props: &[
        prop("canTransform", "can_transform", Function(&CAN_TRANSFORM)),
        prop(
            "handleRequest",
            "handle_request",
            Function(&TRANSFORM_REQUEST),
        ),
        prop("init", "init", Function(&PLUGIN)),
        prop("mimeTypes", "mime_types", List(&Text)),
        prop(
            "transformDefinitions",
            "transform_definitions",
            List(&Kind::Shape(&TRANSFORM_DEFINITION)),
        ),
        prop("transformFile", "transform_file", Function(&TRANSFORM_FILE)),
        prop(
            "transformVariant",
            "transform_variant",
            Function(&TRANSFORM_VARIANT),
        ),
    ],
};

static TRANSFORM_DEFINITION: Shape = Shape {
    name: "TransformDefinition",
    new: &[("key", Text), ("schema", Json)],
    props: &[prop("validate", "validate", Function(&VALIDATE_TRANSFORM))],
};

pub static SHARP: &[Prop] = &[
    prop("sharp", "", Skip),
    prop("slug", "slug", Text),
    prop("dynamic", "dynamic", Toggle(&Kind::Struct(&SHARP_DYNAMIC))),
];

pub static SHARP_COLLECTION: Shape = Shape {
    name: "SharpCollection",
    new: &[],
    props: &[
        prop("constructorOptions", "constructor_options", Document),
        prop("crop", "crop", Bool),
        prop("focalPoint", "focal_point", Bool),
        prop("formatOptions", "format_options", Document),
        prop("resizeOptions", "resize_options", Document),
        prop("trimOptions", "trim_options", Json),
        prop("variants", "variants", List(&Kind::Shape(&IMAGE_SIZE))),
        prop("withMetadata", "with_metadata", Kind::WithMetadata),
    ],
};

static SHARP_DYNAMIC: Shape = Shape {
    name: "SharpDynamic",
    new: &[],
    props: &[
        prop("collections", "collections", Maybe(&List(&Text))),
        prop(
            "fit",
            "fit",
            Kind::Enumeration(
                "images::Fit",
                &[
                    ("contain", "Contain"),
                    ("cover", "Cover"),
                    ("fill", "Fill"),
                    ("inside", "Inside"),
                    ("outside", "Outside"),
                ],
            ),
        ),
        prop("maxHeight", "max_height", Int),
        prop("maxPixels", "max_pixels", Int),
        prop("maxWidth", "max_width", Int),
        prop(
            "position",
            "position",
            Kind::Enumeration(
                "images::Position",
                &[
                    ("attention", "Attention"),
                    ("bottom", "Bottom"),
                    ("center", "Centre"),
                    ("centre", "Centre"),
                    ("east", "Right"),
                    ("entropy", "Entropy"),
                    ("left", "Left"),
                    ("left bottom", "LeftBottom"),
                    ("left top", "LeftTop"),
                    ("north", "Top"),
                    ("northeast", "RightTop"),
                    ("northwest", "LeftTop"),
                    ("right", "Right"),
                    ("right bottom", "RightBottom"),
                    ("right top", "RightTop"),
                    ("south", "Bottom"),
                    ("southeast", "RightBottom"),
                    ("southwest", "LeftBottom"),
                    ("top", "Top"),
                    ("west", "Left"),
                ],
            ),
        ),
        prop("withoutEnlargement", "without_enlargement", Bool),
    ],
};

static UPLOAD_CONFIG: Shape = Shape {
    name: "UploadConfig",
    new: &[],
    props: &[
        prop("abortOnLimit", "abort_on_limit", Bool),
        prop("createParentPath", "create_parent_path", Bool),
        prop("debug", "debug", Bool),
        prop("limits", "limits", Document),
        prop("parseNested", "parse_nested", Bool),
        prop("preserveExtension", "preserve_extension", Json),
        prop("requestSizeLimit", "request_size_limit", Int),
        prop("responseOnLimit", "response_on_limit", Text),
        prop("safeFileNames", "safe_file_names", Json),
        prop("sessions", "sessions", Document),
        prop("tempFileDir", "temp_file_dir", Kind::Path),
        prop("transfer", "transfer", Document),
        prop("transformers", "transformers", Kind::Transformers),
        prop("uploadTimeout", "upload_timeout", Int),
        prop("uriDecodeFileNames", "uri_decode_file_names", Bool),
        prop("useTempFiles", "use_temp_files", Bool),
    ],
};

static AUTH_SETTINGS: Shape = Shape {
    name: "AuthSettings",
    new: &[],
    props: &[
        prop("jwtOrder", "jwt_order", Skip),
        prop("passwordHashIterations", "password_hash_iterations", Int),
    ],
};

pub static COLLECTION_SHAPE: Shape = Shape {
    name: "Collection",
    new: &[("slug", Text)],
    props: COLLECTION,
};

pub static GLOBAL_SHAPE: Shape = Shape {
    name: "Global",
    new: &[("slug", Text)],
    props: GLOBAL,
};

pub static BLOCK_SHAPE: Shape = Shape {
    name: "Block",
    new: &[("slug", Text)],
    props: BLOCK,
};

pub static POOL: &[Prop] = &[
    prop("idleTimeoutMillis", "idle_timeout", Kind::Milliseconds),
    prop("max", "max_connections", Kind::Count),
];

pub static RESEND: Shape = Shape {
    name: "resend_email",
    new: &[
        ("apiKey", Text),
        ("defaultFromAddress", Text),
        ("defaultFromName", Text),
    ],
    props: &[prop("overrideRecipientAddress", "override_recipient", Text)],
};

pub static SMTP_EMAIL: Shape = Shape {
    name: "smtp_email",
    new: &[("defaultFromAddress", Text), ("defaultFromName", Text)],
    props: &[
        prop("overrideRecipientAddress", "override_recipient", Text),
        prop("skipVerify", "skip_verify", Bool),
        prop("transport", "", Kind::SmtpTransport),
        prop("transportOptions", "", Kind::SmtpOptions),
    ],
};

pub static SMTP: &[Prop] = &[
    prop("auth", "", Kind::SmtpLogin),
    prop("debug", "", Skip),
    prop("host", "host", Text),
    prop("ignoreTLS", "ignore_tls", Bool),
    prop("logger", "", Skip),
    prop("pool", "", Skip),
    prop("port", "port", Kind::Port),
    prop("secure", "secure", Bool),
    prop("service", "", Kind::SmtpService),
];

pub static REDIS_KV: Shape = Shape {
    name: "redis_kv",
    new: &[],
    props: &[
        prop("keyPrefix", "key_prefix", Text),
        prop("redisURL", "url", Text),
    ],
};

pub static MONGODB: &[Prop] = &[
    prop("allowAdditionalKeys", "allow_additional_keys", Bool),
    prop("allowIDOnCreate", "allow_id_on_create", Bool),
    prop("autoPluralization", "auto_pluralization", Bool),
    prop(
        "bulkOperationsSingleTransaction",
        "bulk_operations_single_transaction",
        Bool,
    ),
    prop("collation", "collation", Kind::Collation),
    prop("connectOptions", "client_options", Kind::MongodbClient),
    prop("disableFallbackSort", "fallback_sort", Kind::Not),
    prop("disableIndexHints", "index_hints", Kind::Not),
    prop("ensureIndexes", "ensure_indexes", Bool),
    prop("useAlternativeDropDatabase", "clear_instead_of_drop", Bool),
    prop("useBigIntForNumberIDs", "big_int_ids", Bool),
    prop("useJoinAggregations", "join_aggregations", Bool),
];

pub static MONGODB_CLIENT: &[Prop] = &[
    prop("appName", "app_name", Text),
    prop("autoCreate", "", Skip),
    prop("autoIndex", "", Skip),
    prop("bufferCommands", "", Skip),
    prop("connectTimeoutMS", "connect_timeout", Kind::Milliseconds),
    prop("dbName", "default_database", Text),
    prop("directConnection", "direct_connection", Bool),
    prop("heartbeatFrequencyMS", "heartbeat_freq", Kind::Milliseconds),
    prop("localThresholdMS", "local_threshold", Kind::Milliseconds),
    prop("maxConnecting", "max_connecting", Kind::Count),
    prop("maxIdleTimeMS", "max_idle_time", Kind::Milliseconds),
    prop("maxPoolSize", "max_pool_size", Kind::Count),
    prop("minPoolSize", "min_pool_size", Kind::Count),
    prop("monitorCommands", "", Skip),
    prop("replicaSet", "repl_set_name", Text),
    prop("retryReads", "retry_reads", Bool),
    prop("retryWrites", "retry_writes", Bool),
    prop(
        "serverSelectionTimeoutMS",
        "server_selection_timeout",
        Kind::Milliseconds,
    ),
    prop("useNewUrlParser", "", Skip),
    prop("useUnifiedTopology", "", Skip),
];

pub static COLLATION: &[Prop] = &[
    prop(
        "alternate",
        "alternate",
        Kind::Enumeration(
            "CollationAlternate",
            &[("non-ignorable", "NonIgnorable"), ("shifted", "Shifted")],
        ),
    ),
    prop("backwards", "backwards", Bool),
    prop(
        "caseFirst",
        "case_first",
        Kind::Enumeration(
            "CollationCaseFirst",
            &[("lower", "Lower"), ("off", "Off"), ("upper", "Upper")],
        ),
    ),
    prop("caseLevel", "case_level", Bool),
    prop(
        "maxVariable",
        "max_variable",
        Kind::Enumeration(
            "CollationMaxVariable",
            &[("punct", "Punct"), ("space", "Space")],
        ),
    ),
    prop("normalization", "normalization", Bool),
    prop("numericOrdering", "numeric_ordering", Bool),
    prop(
        "strength",
        "strength",
        Kind::Enumeration(
            "CollationStrength",
            &[
                ("1", "Primary"),
                ("2", "Secondary"),
                ("3", "Tertiary"),
                ("4", "Quaternary"),
                ("5", "Identical"),
            ],
        ),
    ),
];

pub static SQLITE: &[Prop] = &[
    prop("allowIDOnCreate", "allow_id_on_create", Bool),
    prop("autoIncrement", "auto_increment", Bool),
    prop("blocksAsJSON", "blocks_as_json", Bool),
    prop("busyTimeout", "busy_timeout", Kind::Milliseconds),
    prop(
        "idType",
        "id_type",
        Kind::Enumeration(
            "IdColumn",
            &[("number", "Serial"), ("uuid", "Uuid"), ("uuidv7", "UuidV7")],
        ),
    ),
    prop("localesSuffix", "locales_suffix", Text),
    prop("push", "push", Bool),
    prop("relationshipsSuffix", "relationships_suffix", Text),
    prop("transactionOptions", "transactions", Kind::Present),
    prop("versionsSuffix", "versions_suffix", Text),
];

pub static POSTGRES: &[Prop] = &[
    prop("allowIDOnCreate", "allow_id_on_create", Bool),
    prop("blocksAsJSON", "blocks_as_json", Bool),
    prop("disableCreateDatabase", "create_database", Kind::Not),
    prop("extensions", "extension", Each(&Text)),
    prop(
        "idType",
        "id_type",
        Kind::Enumeration(
            "IdColumn",
            &[("serial", "Serial"), ("uuid", "Uuid"), ("uuidv7", "UuidV7")],
        ),
    ),
    prop("localesSuffix", "locales_suffix", Text),
    prop("push", "push", Bool),
    prop(
        "readReplicasAfterWriteInterval",
        "read_replicas_after_write_interval",
        Kind::Milliseconds,
    ),
    prop("relationshipsSuffix", "relationships_suffix", Text),
    prop("schemaName", "schema_name", Text),
    prop("tablesFilter", "tables_filter", List(&Text)),
    prop("transactionOptions", "transactions", Bool),
    prop("versionsSuffix", "versions_suffix", Text),
];

pub static CONFIG: &[Prop] = &[
    prop("admin", "admin", Kind::Shape(&ADMIN)),
    prop("auth", "auth", Kind::Struct(&AUTH_SETTINGS)),
    prop("blocks", "block", Each(&Kind::Block)),
    prop("baseAccess", "base_access", Kind::Shape(&BASE_ACCESS)),
    prop("bodyParser", "body_parser", Document),
    prop("collections", "collection", Each(&Kind::Collection)),
    prop("cookiePrefix", "cookie_prefix", Text),
    prop("cors", "cors", Kind::Cors),
    prop("csrf", "csrf", List(&Text)),
    prop("custom", "custom", Document),
    prop("db", "db", Kind::Database),
    prop("editor", "editor", Kind::Editor),
    prop("email", "email", Kind::Email),
    prop("debug", "debug", Bool),
    prop("defaultDepth", "default_depth", Int),
    prop("defaultMaxTextLength", "default_max_text_length", Int),
    prop("endpoints", "endpoint", Each(&Kind::Endpoint)),
    prop("globals", "global", Each(&Kind::Global)),
    prop("graphQL", "graphql", Kind::Shape(&GRAPHQL)),
    prop(
        "hooks",
        "",
        Group(&[
            prop("afterError", "after_error", each!(AFTER_ERROR)),
            prop("afterInit", "after_init", each!(STARTED)),
        ]),
    ),
    prop("i18n", "i18n", Kind::Struct(&I18N)),
    prop("indexSortableFields", "index_sortable_fields", Bool),
    prop("jobs", "jobs", Kind::Shape(&JOBS)),
    prop("kv", "kv", Kind::KeyValue),
    prop(
        "llmInstructions",
        "llm_instructions",
        Toggle(&Kind::Struct(&LLM)),
    ),
    prop("localization", "localization", Kind::Shape(&LOCALIZATION)),
    prop("maxDepth", "max_depth", Int),
    prop("onInit", "on_init", Function(&STARTED)),
    prop("plugins", "plugin", Each(&Kind::Plugin)),
    prop("previousSecrets", "previous_secrets", List(&Text)),
    prop(
        "queryPresets",
        "query_presets",
        Kind::Struct(&QUERY_PRESETS),
    ),
    prop("routes", "routes", Kind::Struct(&ROUTES)),
    prop("secret", "secret", Text),
    prop("serverURL", "server_url", Text),
    prop("storage", "storage", Kind::Storage),
    prop("telemetry", "", Skip),
    prop("typescript", "typescript", Kind::Shape(&TYPESCRIPT_CONFIG)),
    prop("upload", "upload", Kind::Shape(&UPLOAD_CONFIG)),
];

pub static LEXICAL: &[Prop] = &[
    prop("admin", "admin", Kind::Shape(&LEXICAL_ADMIN)),
    prop("interfaceName", "interface_name", Text),
    prop("views", "views", Component),
];

static LEXICAL_ADMIN: Shape = Shape {
    name: "lexical_admin",
    new: &[],
    props: &[
        prop("hideAddBlockButton", "hide_add_block_button", Bool),
        prop(
            "hideDraggableBlockElement",
            "hide_draggable_block_element",
            Bool,
        ),
        prop("hideGutter", "hide_gutter", Bool),
        prop(
            "hideInsertParagraphAtEnd",
            "hide_insert_paragraph_at_end",
            Bool,
        ),
        prop("placeholder", "placeholder", Label),
    ],
};

macro_rules! features {
    ($($key:literal $name:literal [$($prop:expr),*];)+) => {
        &[$((
            $key,
            Shape {
                name: $name,
                new: &[],
                props: &[$($prop),*],
            },
        )),+]
    };
}

static FEATURES: &[(&str, Shape)] = features! {
    "align" "align_feature" [];
    "blockquote" "blockquote_feature" [];
    "blocks" "blocks_feature" [
        prop("blocks", "", Skip),
        prop("inlineBlocks", "", Skip)
    ];
    "bold" "bold_feature" [];
    "checklist" "checklist_feature" [];
    "heading" "heading_feature" [
        prop("enabledHeadingSizes", "enabled_heading_sizes", List(&Text))
    ];
    "horizontalRule" "horizontal_rule_feature" [];
    "indent" "indent_feature" [
        prop("disabledNodes", "disabled_nodes", List(&Text)),
        prop("disableTabNode", "disable_tab_node", Bool)
    ];
    "inlineCode" "inline_code_feature" [];
    "italic" "italic_feature" [];
    "jsxConverter" "debug_jsx_converter_feature" [];
    "link" "link_feature" [
        prop("disabledCollections", "disabled_collections", List(&Text)),
        prop("enabledCollections", "enabled_collections", List(&Text)),
        prop("maxDepth", "max_depth", Int)
    ];
    "orderedList" "ordered_list_feature" [];
    "paragraph" "paragraph_feature" [];
    "relationship" "relationship_feature" [
        prop("disabledCollections", "disabled_collections", List(&Text)),
        prop("enabledCollections", "enabled_collections", List(&Text)),
        prop("maxDepth", "max_depth", Int)
    ];
    "strikethrough" "strikethrough_feature" [];
    "subscript" "subscript_feature" [];
    "superscript" "superscript_feature" [];
    "table" "table_feature" [];
    "testRecorder" "test_recorder_feature" [];
    "textState" "text_state_feature" [prop("state", "state", Json)];
    "toolbarFixed" "fixed_toolbar_feature" [
        prop("applyToFocusedEditor", "apply_to_focused_editor", Bool),
        prop("customGroups", "custom_groups", Json),
        prop(
            "disableIfParentHasFixedToolbar",
            "disable_if_parent_has_fixed_toolbar",
            Bool
        )
    ];
    "toolbarInline" "inline_toolbar_feature" [];
    "treeView" "tree_view_feature" [];
    "underline" "underline_feature" [];
    "unorderedList" "unordered_list_feature" [];
    "upload" "upload_feature" [
        prop("disabledCollections", "disabled_collections", List(&Text)),
        prop("enabledCollections", "enabled_collections", List(&Text)),
        prop("maxDepth", "max_depth", Int)
    ];
};

pub fn lexical_feature(key: &str) -> Option<&'static Shape> {
    let (_, shape) = FEATURES.iter().find(|(own, _)| *own == key)?;
    Some(shape)
}

pub fn is_richtext(name: &str) -> bool {
    matches!(
        name,
        "code_converter" | "html_field" | "lexical" | "lexical_admin"
    ) || FEATURES.iter().any(|(_, shape)| shape.name == name)
}
