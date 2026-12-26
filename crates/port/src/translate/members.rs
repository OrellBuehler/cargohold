#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Constant,
    Undefined,
    Address,
    Bool,
    Bytes,
    Cms,
    Collator,
    Context,
    Cookies,
    Data,
    Date,
    DateFormat,
    Document,
    Documents,
    Entry,
    Enumeration(&'static str, bool),
    Environment,
    Error,
    Fetched,
    Fields(&'static [Member]),
    Flag,
    Form,
    Found,
    Header,
    Headers,
    I18n,
    InlineTask,
    Integer,
    Item,
    Jobs,
    Json,
    Link,
    LinkParams,
    Localization,
    Logger,
    Map,
    Number,
    NumberFormat,
    Object,
    Optional,
    Owned,
    Params,
    Pattern,
    Query,
    Raw,
    Request,
    ResponseHeaders,
    Scalar,
    Set,
    Tasks,
    Text,
    Translate,
    Unknown(&'static str),
}

pub type Member = (&'static str, &'static str, Kind);

use Kind::{
    Address, Bool, Cms, Context, Document, Documents, Enumeration, Fields, Flag, Headers, I18n,
    InlineTask, Integer, Object, Optional, Owned, Request, Scalar, Tasks, Text, Translate,
};

pub const REQUEST: &[Member] = &[
    ("context", ".context", Context),
    ("data", ".data", Optional),
    ("file", ".file", Flag),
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
    ("transactionID", ".transaction", Flag),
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
    ("headers", ".headers", Headers),
    ("ok", ".is_ok()", Bool),
    ("status", ".status", Integer),
    ("statusText", ".status_text", Text),
    ("url", ".url", Text),
];

pub const CMS: &[Member] = &[
    ("config", ".config", Fields(CONFIG)),
    ("db", ".db", Kind::Unknown("payload.db")),
    ("jobs", "", Kind::Jobs),
    ("logger", "", Kind::Logger),
];

pub const CONFIG: &[Member] = &[
    ("localization", ".localization", Kind::Localization),
    ("serverURL", ".server_url", Text),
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

pub const BULK: &[Member] = &[("docs", ".docs", Documents)];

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

pub const LOGIN: &[Member] = &[
    ("exp", ".exp", Scalar),
    ("refreshToken", ".refresh_token", Scalar),
    ("token", ".token", Scalar),
    ("user", ".user", Optional),
];

pub const VARIANTS: &[(&str, &[(&str, &str)])] = &[
    (
        "Api",
        &[("GraphQL", "GraphQL"), ("REST", "Rest"), ("local", "Local")],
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
const COLLECTION: Member = ("collection", ".collection", Fields(&[SLUG]));
const GLOBAL: Member = ("global", ".global", Fields(&[SLUG]));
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
        "AfterErrorArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                CONTEXT,
                ("error", ".error", Kind::Error),
                ("result", ".result", Optional),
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
                ("payload", ".req.cms", Cms),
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
                ("args", ".args", Kind::Unknown("args")),
                ("result", ".result", Kind::Unknown("result")),
            ]),
        )]),
        "AfterForgotPasswordArgs" => table(&[("", Fields(&[REQ, CONTEXT, COLLECTION]))]),
        "BeforeEmailArgs" => table(&[
            (".emails.listed()", Kind::Item),
            (".submission", Fields(AFTER_CHANGE)),
        ]),
        "BeforeSyncArgs" => table(&[(
            "",
            Fields(&[
                REQ,
                COLLECTION_SLUG,
                ("originalDoc", ".original_doc", Object),
                ("payload", ".req.cms", Cms),
                ("searchDoc", ".search_doc", Document),
            ]),
        )]),
        "BreadcrumbArgs" => table(&[
            (".docs", Documents),
            (".doc", Object),
            (".collection", Fields(&[SLUG])),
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
                ("args", ".args", Kind::Unknown("args")),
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
        "HiddenArgs" => table(&[("", Fields(&[("user", ".user", Optional)]))]),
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

const FIELD_OPERATION_ALWAYS: Member = (
    "operation",
    ".operation",
    Enumeration("FieldOperation", false),
);

pub fn is_answer(members: &[Member]) -> bool {
    [AUTHENTICATED, BULK, COUNT, DISTINCT, LOGIN, PAGE].contains(&members)
}
