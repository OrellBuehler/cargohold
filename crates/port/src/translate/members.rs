use super::closures::Work;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nothing {
    Either,
    Null,
    Undefined,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Constant,
    Undefined,
    Access,
    Address,
    Answer,
    BigInt,
    Bool,
    Bytes,
    Choice,
    Class,
    Cms,
    Collator,
    Collections,
    Context,
    Cookies,
    Data,
    Database,
    Date,
    Dated,
    DateFormat,
    Document,
    Documents,
    Drizzle,
    Entry,
    Enumeration(&'static str, bool),
    Environment,
    Error,
    Failure,
    Fetched,
    Fields(&'static [Member]),
    Flag,
    Form,
    Found,
    Function(Work),
    Hash,
    Header,
    Headers,
    I18n,
    InlineTask,
    Integer,
    Item,
    Jobs,
    KeyValues,
    Json,
    Link,
    LinkParams,
    Marks,
    Localization,
    Logger,
    Map,
    Method,
    MaybeDate(Nothing),
    MaybeDrizzle,
    MaybeLink,
    MaybeMap,
    MaybeResponse,
    MaybeSet,
    MaybeSql,
    MaybeTransaction,
    McpItems,
    Number,
    NumberFormat,
    Object,
    Optional,
    Owned,
    Params,
    Parts,
    Pattern,
    Promise,
    Query,
    Raw,
    Refinement,
    Request,
    Response,
    ResponseHeaders,
    Scalar,
    Scheduler,
    Schema,
    SchemaError,
    Sessions,
    Set,
    Sql,
    SqlParts,
    Stripe,
    Table,
    Tables,
    Tasks,
    Text,
    Transaction,
    Translate,
    Unknown(&'static str),
    Upload,
}

pub type Member = (&'static str, &'static str, Kind);

use Kind::{
    Address, Bool, Cms, Context, Document, Documents, Enumeration, Fields, Flag, Headers, I18n,
    InlineTask, Integer, Object, Optional, Owned, Request, Scalar, Tasks, Text, Translate,
};

pub const REQUEST: &[Member] = &[
    ("context", ".context", Context),
    ("data", ".data", Optional),
    ("file", ".file", Kind::Upload),
    ("fileTransform", ".is_file_transform", Bool),
    ("headers", ".headers", Headers),
    ("i18n", ".i18n", I18n),
    ("locale", ".locale", Scalar),
    ("method", ".method.as_str()", Text),
    ("operation", ".operation", Enumeration("Operation", true)),
    ("pathname", ".uri.path()", Text),
    ("payload", ".cms", Cms),
    ("payloadAPI", ".api", Enumeration("Api", false)),
    ("query", ".query", Object),
    (
        "responseHeaders",
        ".response_headers",
        Kind::ResponseHeaders,
    ),
    ("routeParams", ".route_params", Object),
    ("searchParams", ".uri", Kind::Query),
    ("t", ".i18n", Translate),
    ("transactionID", ".transaction", Kind::MaybeTransaction),
    ("url", ".uri", Address),
    ("user", ".user", Optional),
];

pub const ADDRESS: &[Member] = &[
    ("pathname", ".path()", Text),
    ("searchParams", "", Kind::Query),
];

pub const LINK: &[Member] = &[
    ("hash", ".hash()", Text),
    ("host", ".host()", Text),
    ("hostname", ".hostname()", Text),
    ("href", ".href()", Text),
    ("origin", ".origin()", Text),
    ("password", ".password()", Text),
    ("pathname", ".pathname()", Text),
    ("port", ".port()", Text),
    ("protocol", ".protocol()", Text),
    ("search", ".search()", Text),
    ("searchParams", "", Kind::LinkParams),
    ("username", ".username()", Text),
];

pub const FETCHED: &[Member] = &[
    ("body", ".bytes()", Kind::Raw),
    ("headers", ".headers", Headers),
    ("ok", ".is_ok()", Bool),
    ("status", ".status", Integer),
    ("statusText", ".status_text", Text),
    ("url", ".url", Text),
];

pub const CMS: &[Member] = &[
    ("collections", ".config", Kind::Collections),
    ("config", ".config", Fields(CONFIG)),
    ("db", "", Kind::Database),
    ("jobs", "", Kind::Jobs),
    ("kv", ".kv", Kind::KeyValues),
    ("logger", "", Kind::Logger),
];

pub const COLLECTION_IN: &[Member] = &[
    ("auth", "", Fields(AUTH_IN)),
    (
        "customIDType",
        ".and_then(|own| own.custom_id_type)",
        Enumeration("IdType", true),
    ),
    ("slug", ".map(|own| own.slug.as_str())", Scalar),
];

pub const COLLECTION_CONFIG: &[Member] = &[
    ("admin", ".and_then(|own| part_of(&own.admin))", Owned),
    ("auth", "", Fields(AUTH_IN)),
    ("custom", ".and_then(|own| part_of(&own.custom))", Owned),
    ("dbName", ".and_then(|own| part_of(&own.db_name))", Owned),
    (
        "defaultSort",
        ".and_then(|own| part_of(&own.default_sort))",
        Owned,
    ),
    ("fields", ".and_then(|own| part_of(&own.fields))", Owned),
    (
        "flattenedFields",
        ".and_then(|own| part_of(&own.flattened_fields))",
        Owned,
    ),
    ("labels", ".and_then(|own| part_of(&own.labels))", Owned),
    ("orderable", ".is_some_and(|own| own.orderable)", Bool),
    ("slug", ".map(|own| own.slug.as_str())", Scalar),
    ("timestamps", ".is_some_and(|own| own.timestamps)", Bool),
    ("trash", ".is_some_and(|own| own.trash)", Bool),
    ("upload", ".and_then(|own| part_of(&own.upload))", Owned),
    ("versions", ".and_then(|own| part_of(&own.versions))", Owned),
];

pub const AUTH_IN: &[Member] = &[(
    "tokenExpiration",
    ".and_then(|own| own.auth.get()).map(|auth| auth.token_expiration)",
    Scalar,
)];

pub const UPLOAD: &[Member] = &[
    (
        "data",
        ".as_ref().map(|file| file.data.clone()).unwrap_or_default()",
        Kind::Raw,
    ),
    (
        "mimetype",
        ".as_ref().map(|file| file.mimetype.as_str())",
        Scalar,
    ),
    ("name", ".as_ref().map(|file| file.name.as_str())", Scalar),
    ("size", ".as_ref().map(|file| file.size)", Scalar),
];

pub const DATABASE: &[Member] = &[
    (
        "defaultIDType",
        ".db.default_id_type()",
        Enumeration("IdType", false),
    ),
    ("drizzle", ".drizzle()", Kind::Drizzle),
    ("pool", ".drizzle()", Kind::Drizzle),
    ("sessions", "", Kind::Sessions),
    ("tables", "", Kind::Tables),
];

pub const CONFIG: &[Member] = &[
    ("cookiePrefix", ".cookie_prefix", Text),
    ("localization", ".localization", Kind::Localization),
    ("routes", ".routes", Fields(ROUTES)),
    ("serverURL", ".server_url", Text),
];

const ROUTES: &[Member] = &[
    ("admin", ".admin", Text),
    ("api", ".api", Text),
    ("graphQL", ".graphql", Text),
    ("graphQLPlayground", ".graphql_playground", Text),
];

pub const PAGE: &[Member] = &[
    ("docs", ".docs", Documents),
    ("hasNextPage", ".info.has_next_page", Bool),
    ("hasPrevPage", ".info.has_prev_page", Bool),
    ("limit", ".info.limit", Integer),
    ("nextPage", ".info.next_page", Scalar),
    ("page", ".info.page", Integer),
    ("prevPage", ".info.prev_page", Scalar),
    ("totalDocs", ".info.total_docs", Integer),
    ("totalPages", ".info.total_pages", Integer),
];

pub const BULK: &[Member] = &[
    ("docs", ".docs", Documents),
    ("errors", ".errors.listed()", Kind::Item),
];

pub const DISTINCT: &[Member] = &[
    ("hasNextPage", ".info.has_next_page", Bool),
    ("hasPrevPage", ".info.has_prev_page", Bool),
    ("limit", ".info.limit", Integer),
    ("nextPage", ".info.next_page", Scalar),
    ("page", ".info.page", Integer),
    ("prevPage", ".info.prev_page", Scalar),
    ("totalDocs", ".info.total_docs", Integer),
    ("totalPages", ".info.total_pages", Integer),
    ("values", ".values", Documents),
];

pub const COUNT: &[Member] = &[("totalDocs", ".total_docs", Integer)];

pub const AUTHENTICATED: &[Member] = &[
    ("permissions", ".permissions", Kind::Unknown("permissions")),
    ("responseHeaders", ".response_headers", Headers),
    ("user", ".user", Optional),
];

pub const STATS: &[Member] = &[
    ("mtimeMs", ".mtime_ms", Kind::Number),
    ("size", ".size", Kind::Number),
];

pub const LOGIN: &[Member] = &[
    ("exp", ".exp", Scalar),
    ("refreshToken", ".refresh_token", Scalar),
    ("token", ".token", Scalar),
    ("user", ".user", Optional),
];

pub const VARIANTS: &[(&str, &[(&str, &str)])] = &[
    (
        "Api",
        &[
            ("GraphQL", "GraphQL"),
            ("MCP", "Mcp"),
            ("REST", "Rest"),
            ("local", "Local"),
        ],
    ),
    (
        "Operation",
        &[
            ("create", "Create"),
            ("delete", "Delete"),
            ("read", "Read"),
            ("update", "Update"),
            ("validate", "Validate"),
        ],
    ),
    (
        "FieldOperation",
        &[
            ("create", "Create"),
            ("read", "Read"),
            ("update", "Update"),
            ("validate", "Validate"),
        ],
    ),
    (
        "HookOperation",
        &[
            ("autosave", "Autosave"),
            ("count", "Count"),
            ("countVersions", "CountVersions"),
            ("create", "Create"),
            ("delete", "Delete"),
            ("deleteByID", "DeleteById"),
            ("find", "Find"),
            ("findByID", "FindById"),
            ("findDistinct", "FindDistinct"),
            ("findVersionByID", "FindVersionById"),
            ("findVersions", "FindVersions"),
            ("forgotPassword", "ForgotPassword"),
            ("login", "Login"),
            ("read", "Read"),
            ("readDistinct", "ReadDistinct"),
            ("refresh", "Refresh"),
            ("resetPassword", "ResetPassword"),
            ("restoreVersion", "RestoreVersion"),
            ("unlock", "Unlock"),
            ("update", "Update"),
            ("updateByID", "UpdateById"),
            ("validate", "Validate"),
        ],
    ),
    ("IdType", &[("number", "Number"), ("text", "Text")]),
    (
        "ValidateEvent",
        &[("onChange", "Change"), ("submit", "Submit")],
    ),
];

const JOB: Member = ("job", ".job", Object);
const TASKS: Member = ("tasks", ".tasks", Tasks);
const INLINE_TASK: Member = ("inlineTask", ".tasks", InlineTask);
const REQ: Member = ("req", ".req", Request);
const CONTEXT: Member = ("context", ".req.context", Context);
const USER: Member = ("user", ".req.user", Optional);
const DRAFT: Member = ("draft", ".draft", Bool);
pub const MCP_ITEM: &[Member] = &[
    ("collectionSlug", ".collection_slug()", Scalar),
    ("configKey", ".config_key", Text),
    ("globalSlug", ".global_slug()", Scalar),
    ("label", ".label", Text),
    ("mcpName", ".mcp_name", Text),
    ("type", ".type_name()", Text),
];
const OVERRIDE_ACCESS: Member = ("overrideAccess", ".override_access", Bool);
const OPERATION: Member = ("operation", ".operation", Enumeration("Operation", false));
const HOOK_OPERATION: Member = (
    "operation",
    ".operation",
    Enumeration("HookOperation", false),
);
const FIELD_OPERATION: Member = (
    "operation",
    ".operation",
    Enumeration("FieldOperation", true),
);
const ID: Member = ("id", ".id", Scalar);
const DATA: Member = ("data", ".data", Object);
const OWN_DATA: Member = ("data", ".data", Document);
const COLLECTION_SLUG: Member = ("collectionSlug", ".collection_slug", Text);
const COLLECTION: Member = ("collection", ".collection", Fields(COLLECTION_PARTS));
pub const COLLECTION_PARTS: &[Member] = &[
    SLUG,
    ("auth", ".auth.get()", Flag),
    ("timestamps", ".timestamps", Bool),
    ("trash", ".trash", Bool),
    ("upload", ".upload.get()", Flag),
    ("versions", ".versions.get()", Flag),
];
const GLOBAL: Member = ("global", ".global", Fields(GLOBAL_PARTS));
pub const GLOBAL_PARTS: &[Member] = &[SLUG, ("versions", ".versions.get()", Flag)];
const ENTITY_COLLECTION: Member = (
    "collection",
    ".entity",
    Fields(&[("slug", ".collection_slug()", Scalar)]),
);
const ENTITY_GLOBAL: Member = (
    "global",
    ".entity",
    Fields(&[("slug", ".global_slug()", Scalar)]),
);
const FIELD: Member = ("field", ".field", Fields(&[("name", ".name()", Scalar)]));
const OPTIONS: Member = ("options", ".options.listed()", Kind::Item);
const PATH: Member = ("path", ".path.listed()", Kind::Item);
pub const OPERATION_ARGS: &[Member] = &[("id", ".id_ref()", Scalar)];
pub const OPERATION_RESULT: &[Member] = &[
    ("token", ".token_ref()", Scalar),
    ("totalDocs", ".total_docs()", Scalar),
    ("user", ".user_ref()", Optional),
];
const TOKEN: Member = ("token", ".token", Scalar);
const DOC: Member = ("doc", ".doc", Document);
const SIBLING_DATA: Member = ("siblingData", ".sibling_data", Object);
const BLOCK_DATA: Member = ("blockData", ".block_data", Optional);
const ORIGINAL_DOC: Member = ("originalDoc", ".original_doc", Optional);
const PREVIOUS_DOC: Member = ("previousDoc", ".previous_doc", Optional);
const FIND_MANY: Member = ("findMany", ".find_many", Bool);
const SLUG: Member = ("slug", ".slug", Text);

const BEFORE_CHANGE: &[Member] = &[
    REQ,
    CONTEXT,
    COLLECTION,
    OWN_DATA,
    ORIGINAL_DOC,
    OPERATION,
    DRAFT,
    OVERRIDE_ACCESS,
];
const AFTER_CHANGE: &[Member] = &[
    REQ,
    CONTEXT,
    COLLECTION,
    DOC,
    DATA,
    PREVIOUS_DOC,
    OPERATION,
    DRAFT,
    OVERRIDE_ACCESS,
];
const READ: &[Member] = &[REQ, CONTEXT, COLLECTION, DOC, FIND_MANY, OVERRIDE_ACCESS];
const GLOBAL_BEFORE_CHANGE: &[Member] = &[
    REQ,
    CONTEXT,
    GLOBAL,
    OWN_DATA,
    ORIGINAL_DOC,
    OPERATION,
    DRAFT,
    OVERRIDE_ACCESS,
];
const GLOBAL_AFTER_CHANGE: &[Member] = &[
    REQ,
    CONTEXT,
    GLOBAL,
    DOC,
    DATA,
    PREVIOUS_DOC,
    OPERATION,
    DRAFT,
    OVERRIDE_ACCESS,
];
const GLOBAL_READ: &[Member] = &[REQ, CONTEXT, GLOBAL, DOC, FIND_MANY, OVERRIDE_ACCESS];

const URL: &[Member] = &[
    REQ,
    ("data", ".data", Object),
    ("doc", ".data", Object),
    ("frontendURL", ".frontend_url", Scalar),
    ("locale", ".req.locale", Scalar),
    ("token", ".token", Scalar),
];

const FORMAT: Member = ("format", ".format.as_str()", Text);
const INPUT: Member = ("input", ".input", Document);
const PAYLOAD: Member = ("payload", ".req.cms", Cms);
const STRIPE: Member = ("stripe", ".stripe", Kind::Stripe);
const EVENT: Member = ("event", ".event", Kind::Item);
const BATCH: [Member; 5] = [
    REQ,
    FORMAT,
    ("batchNumber", ".batch_number", Integer),
    ("originalData", ".original_data", Documents),
    ("totalBatches", ".total_batches", Integer),
];
const BATCH_DATA: Member = ("data", ".data", Documents);
const EXPORT_DOC: Member = ("exportDoc", ".export_doc", Object);
const IMPORT_DOC: Member = ("importDoc", ".import_doc", Object);
const EXPORT_BATCH: &[Member] = &[
    BATCH[0], BATCH[1], BATCH[2], BATCH[3], BATCH[4], BATCH_DATA, EXPORT_DOC,
];
const IMPORT_BATCH: &[Member] = &[
    BATCH[0], BATCH[1], BATCH[2], BATCH[3], BATCH[4], BATCH_DATA, IMPORT_DOC,
];
const IMPORTED_BATCH: &[Member] = &[
    BATCH[0],
    BATCH[1],
    BATCH[2],
    BATCH[3],
    BATCH[4],
    IMPORT_DOC,
    ("result", ".result", Fields(IMPORT_RESULT)),
];
const IMPORT_RESULT: &[Member] = &[
    ("errors", ".errors", Kind::Raw),
    ("imported", ".imported", Integer),
    ("total", ".total", Integer),
    ("updated", ".updated", Integer),
];
pub const PARSED: &[Member] = &[
    ("data", ".data", Owned),
    ("error", ".error", Kind::SchemaError),
    ("success", ".success", Bool),
];
pub const TOOL_RESPONSE: &[Member] = &[
    ("content", ".content", Kind::Item),
    ("doc", ".doc", Optional),
    ("isError", ".is_error", Scalar),
    ("structuredContent", ".structured_content", Owned),
];
pub const AFTER_SCHEDULE: &[Member] = &[
    REQ,
    (
        "defaultAfterSchedule",
        ".default_after_schedule",
        Kind::Scheduler,
    ),
    ("error", ".outcome.schedule_error()", Kind::Failure),
    ("job", ".outcome.schedule_job()", Optional),
    ("jobStats", ".job_stats", Optional),
    ("queueable", ".queueable", Fields(QUEUEABLE)),
    ("status", ".outcome.schedule_status()", Text),
];
pub const BEFORE_SCHEDULE: &[Member] = &[
    REQ,
    (
        "defaultBeforeSchedule",
        ".default_before_schedule",
        Kind::Scheduler,
    ),
    ("jobStats", ".job_stats", Optional),
    ("queueable", ".queueable", Fields(QUEUEABLE)),
];
pub const DECISION: &[Member] = &[
    ("input", ".input", Optional),
    ("shouldSchedule", ".should_schedule", Bool),
    ("waitUntil", ".wait_until", Scalar),
];
pub const QUEUEABLE: &[Member] = &[
    ("scheduleConfig", ".schedule_config", Fields(SCHEDULE)),
    ("taskConfig", ".task_config", Fields(OWN_JOB)),
    ("workflowConfig", ".workflow_config", Fields(OWN_JOB)),
];
pub const OWN_JOB: &[Member] = &[("slug", ".as_ref().map(|own| &own.slug)", Scalar)];
const SCHEDULE: &[Member] = &[("cron", ".cron", Text), ("queue", ".queue", Text)];
const AFTER_ERROR: &[Member] = &[
    REQ,
    CONTEXT,
    ("collection", ".collection", Fields(OWN_JOB)),
    ("error", ".error", Kind::Error),
    ("result", ".result", Optional),
];
const MCP: Member = (
    "authorizedMCP",
    ".mcp",
    Fields(&[OVERRIDE_ACCESS, ("user", ".user", Optional)]),
);

pub struct Parameters {
    pub name: &'static str,
    pub places: &'static [(&'static str, Kind)],
}

const fn table(places: &'static [(&'static str, Kind)]) -> Parameters {
    Parameters {
        name: "args",
        places,
    }
}

pub fn parameters(args: &str, output: &str, is_positional: bool) -> Option<Parameters> {
    Some(match args {
        "AccessArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                CONTEXT,
                SLUG,
                ID,
                ("data", ".data", Optional),
                ("isReadingStaticFile", ".is_reading_static_file", Bool),
            ]),
        )]),
        "AdminAccessArgs" => table(&[("", Fields(&[REQ, SLUG]))]),
        "AfterChangeArgs" => table(&[("", Fields(AFTER_CHANGE))]),
        "GlobalAfterChangeArgs" => table(&[("", Fields(GLOBAL_AFTER_CHANGE))]),
        "AfterDeleteArgs" => table(&[("", Fields(&[REQ, CONTEXT, COLLECTION, ID, DOC]))]),
        "AfterErrorArgs" => table(&[("", Fields(AFTER_ERROR))]),
        "AfterScheduleArgs" => table(&[("", Fields(AFTER_SCHEDULE))]),
        "AfterToolCallArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                INPUT,
                ("response", ".response", Fields(TOOL_RESPONSE)),
                ("toolName", ".tool_name", Text),
            ]),
        )]),
        "AccessResultArgs" => table(&[(
            "",
            Fields(&[
                ("req", ".args.req", Request),
                ("accessKey", ".access_key", Text),
                ("accessResult", ".access_result", Kind::Access),
                ("data", ".args.data", Optional),
                ("id", ".args.id", Scalar),
                ("slug", ".args.slug", Text),
            ]),
        )]),
        "CartItemMatcherArgs" => table(&[(
            "",
            Fields(&[
                ("existingItem", ".existing_item", Document),
                ("newItem", ".new_item", Document),
            ]),
        )]),
        "ConfirmOrderArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                OWN_DATA,
                ("cartsSlug", ".carts_slug", Text),
                ("customersSlug", ".customers_slug", Text),
                (
                    "finalizeOrder",
                    ".finalize_order",
                    Kind::Unknown("finalizeOrder"),
                ),
                ("ordersSlug", ".orders_slug", Text),
                ("transactionsSlug", ".transactions_slug", Text),
            ]),
        )]),
        "AfterLogoutArgs" | "AfterMeArgs" => table(&[("", Fields(&[REQ, CONTEXT, COLLECTION]))]),
        "AfterRefreshArgs" => table(&[(
            "",
            Fields(&[REQ, CONTEXT, COLLECTION, ("exp", ".exp", Scalar), TOKEN]),
        )]),
        "AuthEmailArgs" => table(&[(
            "",
            Fields(&[REQ, ("token", ".token", Text), ("user", ".user", Object)]),
        )]),
        "AuthStrategyArgs" => table(&[(
            "",
            Fields(&[
                ("canSetHeaders", ".can_set_headers", Bool),
                ("headers", ".headers", Headers),
                PAYLOAD,
                ("strategyName", ".strategy_name", Text),
            ]),
        )]),
        "AfterOperationArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                CONTEXT,
                HOOK_OPERATION,
                OVERRIDE_ACCESS,
                COLLECTION,
                ("args", ".args", Fields(OPERATION_ARGS)),
                ("result", ".result", Fields(OPERATION_RESULT)),
            ]),
        )]),
        "AfterForgotPasswordArgs" => table(&[("", Fields(&[REQ, CONTEXT, COLLECTION]))]),
        "BeforeEmailArgs" => table(&[
            (".emails.listed()", Kind::Item),
            (".submission", Fields(AFTER_CHANGE)),
        ]),
        "BeforeScheduleArgs" => table(&[("", Fields(BEFORE_SCHEDULE))]),
        "BeforeSyncArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                COLLECTION_SLUG,
                ("originalDoc", ".original_doc", Object),
                PAYLOAD,
                ("searchDoc", ".search_doc", Document),
            ]),
        )]),
        "BreadcrumbArgs" => table(&[
            (".docs", Documents),
            (".doc", Object),
            (".collection", Fields(COLLECTION_PARTS)),
            (".req", Request),
        ]),
        "BaseFilterArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                ("limit", ".limit", Kind::Number),
                ("page", ".page", Kind::Number),
                ("sort", ".sort", Scalar),
            ]),
        )]),
        "BeforeChangeArgs" | "BeforeValidateArgs" => table(&[("", Fields(BEFORE_CHANGE))]),
        "GlobalBeforeValidateArgs" => table(&[("", Fields(GLOBAL_BEFORE_CHANGE))]),
        "BeforeDeleteArgs" => {
            table(&[("", Fields(&[REQ, CONTEXT, COLLECTION, ID, OVERRIDE_ACCESS]))])
        }
        "BeforeOperationArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                CONTEXT,
                HOOK_OPERATION,
                OVERRIDE_ACCESS,
                ENTITY_COLLECTION,
                ENTITY_GLOBAL,
                ("args", ".args", Fields(OPERATION_ARGS)),
            ]),
        )]),
        "Cms" => Parameters {
            name: "cms",
            places: &[("", Cms)],
        },
        "ConcurrencyArgs" => table(&[(
            "",
            Fields(&[("input", ".input", Object), ("queue", ".queue", Text)]),
        )]),
        "ConditionArgs" => table(&[
            (".data", Object),
            (".sibling_data", Object),
            (
                "",
                Fields(&[
                    BLOCK_DATA,
                    FIELD_OPERATION_ALWAYS,
                    ("path", ".path", Kind::Unknown("path")),
                    ("user", ".user", Optional),
                ]),
            ),
        ]),
        "DefaultValueArgs" => {
            table(&[("", Fields(&[REQ, USER, ("locale", ".req.locale", Scalar)]))])
        }
        "Document" if output == "Value" => Parameters {
            name: "doc",
            places: &[("", Object)],
        },
        "Document" => Parameters {
            name: "doc",
            places: &[("", Fields(&[("doc", "", Object)]))],
        },
        "ExternalHeadersArgs" => table(&[
            (".headers", Headers),
            (
                "",
                Fields(&[
                    ("isSameOrigin", ".is_same_origin", Bool),
                    ("url", ".url", Scalar),
                ]),
            ),
        ]),
        "ExportBatchArgs" => table(&[("", Fields(EXPORT_BATCH))]),
        "FieldTransformArgs" => table(&[(
            "",
            Fields(&[
                FORMAT,
                OWN_DATA,
                ("columnName", ".column_name", Text),
                ("siblingData", ".sibling_data", Document),
                ("siblingDoc", ".sibling_doc", Document),
                ("value", ".value", Kind::Item),
            ]),
        )]),
        "FilterLocalesArgs" => table(&[(
            "",
            Fields(&[REQ, ("locales", ".locales.listed()", Kind::Item)]),
        )]),
        "FieldAccessArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                ID,
                ("data", ".data", Optional),
                ("doc", ".doc", Optional),
                ("siblingData", ".sibling_data", Optional),
                BLOCK_DATA,
            ]),
        )]),
        "FieldHookArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                CONTEXT,
                ENTITY_COLLECTION,
                ENTITY_GLOBAL,
                FIELD,
                PATH,
                ("value", ".value", Owned),
                ("data", ".data", Optional),
                SIBLING_DATA,
                BLOCK_DATA,
                ORIGINAL_DOC,
                PREVIOUS_DOC,
                ("previousSiblingDoc", ".previous_sibling_doc", Optional),
                ("previousValue", ".previous_value", Owned),
                FIELD_OPERATION,
                DRAFT,
                FIND_MANY,
                OVERRIDE_ACCESS,
                ("showHiddenFields", ".show_hidden_fields", Bool),
                ("currentDepth", ".current_depth", Scalar),
                ("depth", ".depth", Scalar),
            ]),
        )]),
        "CanTransformArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                COLLECTION_SLUG,
                ("doc", ".doc", Object),
                ("documentID", ".document_id", Optional),
                ("mimeType", ".mime_type", Text),
                (
                    "operation",
                    ".operation",
                    Enumeration("TransformOperation", false),
                ),
                ("originalDoc", ".original_doc", Object),
                ("variantName", ".variant_name", Scalar),
            ]),
        )]),
        "ClientUpload" => table(&[("", Fields(&[REQ, ("collectionSlug", ".collection", Text)]))]),
        "CloudFile" => table(&[(
            "",
            Fields(&[
                ("collection", "", Fields(&[("slug", ".collection", Text)])),
                ("filename", ".filename", Text),
                ("prefix", ".prefix", Text),
                (
                    "size",
                    ".variant.as_ref()",
                    Fields(&[("name", ".map(|size| size.name.as_str())", Scalar)]),
                ),
            ]),
        )]),
        "s3::Download" => table(&[(
            "",
            Fields(&[
                REQ,
                ("collection", "", Fields(&[("slug", ".collection", Text)])),
                ("filename", ".filename", Text),
            ]),
        )]),
        "DocUrlArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                COLLECTION_SLUG,
                ("defaultURL", ".default_url", Text),
                ("doc", ".doc", Object),
                ("viewType", ".view_type", Scalar),
            ]),
        )]),
        "FilterOptionsArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                USER,
                ID,
                DATA,
                SIBLING_DATA,
                BLOCK_DATA,
                ("relationTo", ".relation_to", Scalar),
            ]),
        )]),
        "FilterConstraintsArgs" => table(&[("", Fields(&[REQ, OPTIONS, DATA]))]),
        "GlobalReadHookArgs" => table(&[("", Fields(GLOBAL_READ))]),
        "ReadHookArgs" => table(&[("", Fields(READ))]),
        "SelectFilterOptionsArgs" => table(&[("", Fields(&[REQ, OPTIONS, DATA, SIBLING_DATA]))]),
        "HeaderMap" => Parameters {
            name: "headers",
            places: &[("", Fields(&[("headers", "", Headers)]))],
        },
        "GenerateArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                ("collectionConfig", ".entity", ENTITY_COLLECTION.2),
                ("collectionSlug", ".entity.collection_slug()", Scalar),
                ("doc", ".doc", Object),
                ("globalConfig", ".entity", ENTITY_GLOBAL.2),
                ("globalSlug", ".entity.global_slug()", Scalar),
                ("id", ".data.prop(\"id\")", Kind::Json),
                ("locale", ".locale", Scalar),
                ("title", ".data.prop(\"title\")", Kind::Json),
            ]),
        )]),
        "ImportBatchArgs" => table(&[("", Fields(IMPORT_BATCH))]),
        "ImportedBatchArgs" => table(&[("", Fields(IMPORTED_BATCH))]),
        "InitiatePaymentArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                (
                    "data",
                    "",
                    Fields(&[
                        ("billingAddress", ".billing_address", Owned),
                        ("cart", ".cart", Document),
                        ("currency", ".currency", Text),
                        ("customerEmail", ".customer_email", Text),
                        ("shippingAddress", ".shipping_address", Owned),
                    ]),
                ),
                ("customersSlug", ".customers_slug", Text),
                ("transactionsSlug", ".transactions_slug", Text),
            ]),
        )]),
        "LimitArgs" => table(&[("", Fields(&[REQ]))]),
        "AuthorizeMcpArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                OVERRIDE_ACCESS,
                ("isHTTP", ".is_http", Bool),
                (
                    "pluginConfig",
                    "",
                    Fields(&[("items", ".items", Kind::McpItems)]),
                ),
            ]),
        )]),
        "McpAccessArgs" => table(&[("", Fields(&[REQ, SLUG]))]),
        "OauthTokenArgs" => table(&[("", Fields(&[REQ, ("token", ".token", Text)]))]),
        "OverrideResponseArgs" => table(&[
            (".response", Fields(TOOL_RESPONSE)),
            (".doc", Document),
            (".req", Request),
        ]),
        "ProductsValidationArgs" => table(&[(
            "",
            Fields(&[
                (
                    "currenciesConfig",
                    ".currencies",
                    Kind::Unknown("currenciesConfig"),
                ),
                ("currency", ".currency", Text),
                ("product", ".product", Document),
                ("quantity", ".quantity", Kind::Number),
                ("variant", ".variant", Optional),
            ]),
        )]),
        "PromptArgs" => table(&[("", Fields(&[REQ, INPUT]))]),
        "ResourceArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                ("params", ".params", Document),
                ("uri", ".uri", Fields(&[("href", "", Text)])),
            ]),
        )]),
        "SentryContextArgs" => table(&[(
            "",
            Fields(&[
                ("args", ".args", Fields(AFTER_ERROR)),
                ("defaultContext", ".default_context", Document),
            ]),
        )]),
        "StripeEventArgs" => table(&[("", Fields(&[REQ, EVENT, STRIPE]))]),
        "StripeWebhookArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                EVENT,
                PAYLOAD,
                STRIPE,
                ("config", ".req.cms.config", Fields(CONFIG)),
                ("pluginConfig", ".options", Kind::Unknown("pluginConfig")),
            ]),
        )]),
        "ToolArgs" => table(&[("", Fields(&[REQ, INPUT, MCP, SLUG]))]),
        "User" => Parameters {
            name: "user",
            places: &[("", Object)],
        },
        "HiddenArgs" => table(&[("", Fields(&[("user", ".user", Optional)]))]),
        "&mut Refinement" if is_positional => table(&[("", Fields(REFINEMENT))]),
        "&mut Refinement" => table(&[(".value", Kind::Json), ("", Fields(REFINEMENT))]),
        "&Value" => Parameters {
            name: "issue",
            places: &[("", Kind::Item)],
        },
        "Option<&Value>" => Parameters {
            name: "value",
            places: &[("", Kind::Json)],
        },
        "I18n" => Parameters {
            name: "i18n",
            places: &[("", Fields(&[("i18n", "", I18n), ("t", "", Translate)]))],
        },
        "LoginHookArgs" => table(&[(
            "",
            Fields(&[REQ, CONTEXT, COLLECTION, ("user", ".user", Document), TOKEN]),
        )]),
        "Req" if output != "Response" => Parameters {
            name: "req",
            places: &[("", Fields(&[("req", "", Request)]))],
        },
        "Req" => Parameters {
            name: "req",
            places: &[("", Request)],
        },
        "SkipSyncArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                COLLECTION_SLUG,
                ("doc", ".doc", Object),
                ("locale", ".locale", Scalar),
            ]),
        )]),
        "SlugifyArgs" => table(&[(
            "",
            Fields(&[REQ, DATA, ("valueToSlugify", ".value_to_slugify", Owned)]),
        )]),
        "TaskArgs" => table(&[(
            "",
            Fields(&[REQ, ("input", ".input", Object), JOB, TASKS, INLINE_TASK]),
        )]),
        "TaskCallbackArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                ("input", ".input", Optional),
                JOB,
                ("taskStatus", ".task_status", Optional),
            ]),
        )]),
        "WorkflowArgs" => table(&[("", Fields(&[REQ, JOB, TASKS, INLINE_TASK]))]),
        "UrlArgs" if is_positional => table(&[(".data", Object), ("", Fields(URL))]),
        "UrlArgs" => table(&[("", Fields(URL))]),
        "ValidateArgs" => table(&[
            (".value", Owned),
            (
                "",
                Fields(&[
                    REQ,
                    ID,
                    PATH,
                    DATA,
                    SIBLING_DATA,
                    BLOCK_DATA,
                    FIELD_OPERATION,
                    ("event", ".event", Enumeration("ValidateEvent", true)),
                    ("overrideAccess", ".override_access", Bool),
                    ("previousValue", ".previous_value", Owned),
                    ("preferences", ".preferences", Optional),
                ]),
            ),
        ]),
        _ => return None,
    })
}

pub const REFINEMENT: &[Member] = &[
    ("issues", "", Kind::Refinement),
    ("value", ".value", Kind::Json),
];

const FIELD_OPERATION_ALWAYS: Member = (
    "operation",
    ".operation",
    Enumeration("FieldOperation", false),
);

pub fn is_answer(members: &[Member]) -> bool {
    [
        AUTHENTICATED,
        BULK,
        COUNT,
        DISTINCT,
        IMPORT_RESULT,
        LOGIN,
        PAGE,
        TOOL_RESPONSE,
    ]
    .contains(&members)
}
