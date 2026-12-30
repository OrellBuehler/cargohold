use super::{
    ACCESS, BEFORE_CHANGE, Change, FIELD_ACCESS, FIELD_ACCESS_GROUP, Kind, List, Prop, Shape,
    Signature, Text, asynchronous, prop, synchronous, throwing,
};
use Kind::{
    Args, Bool, Changes, Document, Each, Entries, Enumeration, Function, Group, Handlers, Int,
    Json, Or, Skip, Toggle,
};

pub static PRIORITY: Signature = asynchronous("Document", "Value");
static BEFORE_EMAIL: Signature = asynchronous("BeforeEmailArgs", "Emails");
static BEFORE_SYNC: Signature = asynchronous("BeforeSyncArgs", "Option<Document>");
pub static BEFORE_EXPORT: Signature = throwing("FieldTransformArgs", "Option<Value>", "None");
pub static BEFORE_IMPORT: Signature = throwing("FieldTransformArgs", "Option<Value>", "None");
static BREADCRUMB_LABEL: Signature = synchronous("BreadcrumbArgs", "Option<Value>", "None");
static BREADCRUMB_URL: Signature = synchronous("BreadcrumbArgs", "String", "String::new()");
static GENERATE: Signature = asynchronous("GenerateArgs", "String");
static GENERATE_IMAGE: Signature = asynchronous("GenerateArgs", "Value");
static SKIP_SYNC: Signature = asynchronous("SkipSyncArgs", "bool");

static ITEM_MATCHER: Signature = synchronous("CartItemMatcherArgs", "bool", "false");
static INITIATE_PAYMENT: Signature = asynchronous("InitiatePaymentArgs", "Value");
static CONFIRM_ORDER: Signature = asynchronous("ConfirmOrderArgs", "Value");
static PRODUCTS_VALIDATION: Signature = asynchronous("ProductsValidationArgs", "()");
static STRIPE_EVENT: Signature = asynchronous("StripeEventArgs", "()");
pub static STRIPE_WEBHOOK: Signature = asynchronous("StripeWebhookArgs", "()");
static STRIPE_REST: Signature = asynchronous("Req", "bool");

static AFTER_EXPORT: Signature = asynchronous("ExportBatchArgs", "()");
static AFTER_IMPORT: Signature = asynchronous("ImportedBatchArgs", "()");
pub static CHANGE_EXPORT: Signature = asynchronous("ExportBatchArgs", "Vec<Document>");
pub static CHANGE_IMPORT: Signature = asynchronous("ImportBatchArgs", "Vec<Document>");
pub static LIMIT: Signature = asynchronous("LimitArgs", "i64");

pub static ACCESS_RESULT: Signature = asynchronous("AccessResultArgs", "Access");
pub static ALL_TENANTS: Signature = synchronous("User", "bool", "false");

static SENTRY_CONTEXT: Signature = asynchronous("SentryContextArgs", "Document");

static AFTER_TOOL_CALL: Signature = asynchronous("AfterToolCallArgs", "ToolResponse");
static AUTHENTICATE: Signature = asynchronous("OauthTokenArgs", "Option<User>");
pub static AUTHORIZE: Signature = asynchronous("AuthorizeMcpArgs", "AuthorizedMcp");
static EXCHANGE_TOKEN: Signature = asynchronous("ExchangeTokenArgs", "Option<OauthTokens>");
static ISSUE_TOKEN: Signature = asynchronous("IssueTokenArgs", "OauthTokens");
static MCP_ACCESS: Signature = asynchronous("McpAccessArgs", "bool");
static OAUTH_RESOURCE: Signature = synchronous("Req", "String", "String::new()");
static OAUTH_SERVERS: Signature = asynchronous("Req", "Vec<String>");
pub static PROMPT: Signature = asynchronous("PromptArgs", "PromptResponse");
static REFRESH_TOKEN: Signature = asynchronous("RefreshTokenArgs", "Option<OauthTokens>");
pub static RESOURCE: Signature = asynchronous("ResourceArgs", "ResourceResponse");
pub static RESPONSE: Signature =
    synchronous("OverrideResponseArgs", "ToolResponse", "args.response");
pub static TOOL: Signature = asynchronous("ToolArgs", "ToolResponse");

const fn shape(name: &'static str, props: &'static [Prop]) -> Shape {
    Shape {
        name,
        new: &[],
        props,
    }
}

const fn changes(key: &'static str, setter: &'static str, slug: &'static str) -> Prop {
    prop(key, setter, Changes(Change::Override(slug)))
}

static ACCESS_RULES: Shape = shape(
    "EcommerceAccess",
    &[
        prop(
            "adminOnlyFieldAccess",
            "admin_only_field_access",
            Function(&FIELD_ACCESS),
        ),
        prop(
            "adminOrPublishedStatus",
            "admin_or_published_status",
            Function(&ACCESS),
        ),
        prop(
            "customerOnlyFieldAccess",
            "customer_only_field_access",
            Function(&FIELD_ACCESS),
        ),
        prop("isAdmin", "is_admin", Function(&ACCESS)),
        prop("isAuthenticated", "is_authenticated", Function(&ACCESS)),
        prop("isCustomer", "is_customer", Function(&FIELD_ACCESS)),
        prop("isDocumentOwner", "is_document_owner", Function(&ACCESS)),
        prop("publicAccess", "public_access", Function(&ACCESS)),
    ],
);

static ADDRESSES: Shape = shape(
    "AddressesOptions",
    &[
        prop(
            "addressFields",
            "address_fields",
            Changes(Change::Fields("address")),
        ),
        changes(
            "addressesCollectionOverride",
            "addresses_collection_override",
            "addresses",
        ),
        prop(
            "supportedCountries",
            "supported_countries",
            List(&Args(&[("value", Text), ("label", Text)])),
        ),
    ],
);

static CARTS: Kind = Kind::Shape(&shape(
    "CartsOptions",
    &[
        prop("allowGuestCarts", "allow_guest_carts", Bool),
        prop(
            "cartItemMatcher",
            "cart_item_matcher",
            Function(&ITEM_MATCHER),
        ),
        changes(
            "cartsCollectionOverride",
            "carts_collection_override",
            "carts",
        ),
    ],
));

static CURRENCIES: Shape = Shape {
    name: "Currencies",
    new: &[
        ("defaultCurrency", Text),
        ("supportedCurrencies", List(&Kind::Currency)),
    ],
    props: &[],
};

pub static CURRENCY: Shape = Shape {
    name: "Currency",
    new: &[
        ("code", Text),
        ("decimals", Int),
        ("label", Text),
        ("symbol", Text),
    ],
    props: &[prop("symbolDisplay", "symbol_display", Text)],
};

static ORDERS: Kind = Kind::Shape(&shape(
    "OrdersOptions",
    &[changes(
        "ordersCollectionOverride",
        "orders_collection_override",
        "orders",
    )],
));

static PRODUCTS: Kind = Kind::Shape(&shape(
    "ProductsOptions",
    &[
        changes(
            "productsCollectionOverride",
            "products_collection_override",
            "products",
        ),
        prop("validation", "validation", Function(&PRODUCTS_VALIDATION)),
        prop("variants", "variants", Toggle(&VARIANTS)),
    ],
));

static SLUGS: Shape = shape(
    "Slugs",
    &[
        prop("addresses", "addresses", Text),
        prop("carts", "carts", Text),
        prop("customers", "customers", Text),
        prop("orders", "orders", Text),
        prop("products", "products", Text),
        prop("transactions", "transactions", Text),
        prop("variantOptions", "variant_options", Text),
        prop("variantTypes", "variant_types", Text),
        prop("variants", "variants", Text),
    ],
);

static TRANSACTIONS: Kind = Kind::Shape(&shape(
    "TransactionsOptions",
    &[changes(
        "transactionsCollectionOverride",
        "transactions_collection_override",
        "transactions",
    )],
));

static VARIANTS: Kind = Kind::Shape(&shape(
    "VariantsOptions",
    &[
        changes(
            "variantOptionsCollectionOverride",
            "variant_options_collection_override",
            "variantOptions",
        ),
        changes(
            "variantTypesCollectionOverride",
            "variant_types_collection_override",
            "variantTypes",
        ),
        changes(
            "variantsCollectionOverride",
            "variants_collection_override",
            "variants",
        ),
    ],
));

pub static STRIPE_ADAPTER: Shape = shape(
    "StripeAdapterOptions",
    &[
        prop("apiVersion", "api_version", Text),
        prop("appInfo", "", Skip),
        prop("label", "label", Text),
        prop("publishableKey", "", Skip),
        prop("secretKey", "secret_key", Text),
        prop("webhookSecret", "webhook_secret", Text),
        prop("webhooks", "webhook", Handlers(&STRIPE_EVENT)),
    ],
);

pub static PAYMENT_ADAPTER: Shape = Shape {
    name: "PaymentAdapter",
    new: &[
        ("name", Text),
        ("group", Kind::Field),
        ("initiatePayment", Function(&INITIATE_PAYMENT)),
        ("confirmOrder", Function(&CONFIRM_ORDER)),
    ],
    props: &[
        prop("endpoints", "endpoint", Each(&Kind::Endpoint)),
        prop("label", "label", Text),
    ],
};

const STATUSES: Kind = Enumeration(
    "VersionStatus",
    &[("draft", "Draft"), ("published", "Published")],
);
static MOST: Kind = Kind::Called("Limit::function", &LIMIT);

static EXPORTS: Kind = Kind::Shape(&shape(
    "ExportOptions",
    &[
        prop("batchSize", "batch_size", Int),
        prop("disableDownload", "disable_download", Bool),
        prop("disableJobsQueue", "disable_jobs_queue", Bool),
        prop("disableSave", "disable_save", Bool),
        prop(
            "format",
            "format",
            Enumeration("Format", &[("csv", "Csv"), ("json", "Json")]),
        ),
        prop(
            "hooks",
            "",
            Group(&[
                prop("after", "after", Function(&AFTER_EXPORT)),
                prop("before", "before", Function(&CHANGE_EXPORT)),
            ]),
        ),
        prop("limit", "limit", Or(&Int, &MOST)),
        changes("overrideCollection", "override_collection", "exports"),
    ],
));

static IMPORTS: Kind = Kind::Shape(&shape(
    "ImportOptions",
    &[
        prop("batchSize", "batch_size", Int),
        prop("defaultVersionStatus", "default_version_status", STATUSES),
        prop("disableJobsQueue", "disable_jobs_queue", Bool),
        prop(
            "hooks",
            "",
            Group(&[
                prop("after", "after", Function(&AFTER_IMPORT)),
                prop("before", "before", Function(&CHANGE_IMPORT)),
            ]),
        ),
        prop("limit", "limit", Or(&Int, &MOST)),
        changes("overrideCollection", "override_collection", "imports"),
    ],
));

static TRANSFERRED: Shape = Shape {
    name: "ImportExportCollection",
    new: &[("slug", Text)],
    props: &[
        prop("export", "export", Toggle(&EXPORTS)),
        prop("import", "import", Toggle(&IMPORTS)),
        prop("versions", "", Skip),
    ],
};

static TENANT_COLLECTION: Kind = Kind::Shape(&shape(
    "TenantCollection",
    &[
        prop(
            "accessResultOverride",
            "access_result_override",
            Function(&ACCESS_RESULT),
        ),
        prop("customTenantField", "custom_tenant_field", Bool),
        prop("isGlobal", "is_global", Bool),
        prop(
            "tenantFieldOverrides",
            "tenant_field_overrides",
            Changes(Change::Field("tenant")),
        ),
        prop("useBaseFilter", "use_base_filter", Bool),
        prop("useBaseListFilter", "use_base_list_filter", Bool),
        prop("useTenantAccess", "use_tenant_access", Bool),
    ],
));

static TENANTS_ARRAY: Shape = shape(
    "TenantsArrayFieldOptions",
    &[
        prop(
            "arrayFieldAccess",
            "array_field_access",
            Kind::Struct(&FIELD_ACCESS_GROUP),
        ),
        prop("arrayFieldName", "array_field_name", Text),
        prop("arrayTenantFieldName", "array_tenant_field_name", Text),
        prop("includeDefaultField", "include_default_field", Bool),
        prop("rowFields", "row_fields", List(&Kind::Field)),
        prop(
            "tenantFieldAccess",
            "tenant_field_access",
            Kind::Struct(&FIELD_ACCESS_GROUP),
        ),
    ],
);

static REST: Shape = shape(
    "StripeRest",
    &[
        prop("access", "access", Function(&STRIPE_REST)),
        prop("allowedMethods", "allowed_methods", List(&Text)),
    ],
);

static SYNC: Shape = Shape {
    name: "StripeSync",
    new: &[
        ("collection", Text),
        (
            "stripeResourceType",
            Enumeration(
                "StripeResource",
                &[("customers", "Customers"), ("products", "Products")],
            ),
        ),
    ],
    props: &[
        prop(
            "fields",
            "field",
            Each(&Args(&[("fieldPath", Text), ("stripeProperty", Text)])),
        ),
        prop("stripeResourceTypeSingular", "", Skip),
    ],
};

static ENTITY: Kind = Kind::Shape(&shape(
    "McpEntity",
    &[
        prop("description", "description", Text),
        prop("overrideResponse", "override_response", Function(&RESPONSE)),
        prop("tools", "tool", Kind::Tools),
    ],
));

pub static MCP_TOOL: Kind = Kind::Shape(&shape(
    "McpTool",
    &[
        prop("access", "access", Function(&MCP_ACCESS)),
        prop("annotations", "annotations", Document),
        prop("description", "description", Text),
        prop("handler", "handler", Function(&TOOL)),
        prop("input", "input", Json),
        prop("output", "output", Json),
        prop("overrideResponse", "override_response", Function(&RESPONSE)),
    ],
));

static MCP_PROMPT: Kind = Kind::Shape(&shape(
    "McpPrompt",
    &[
        prop("access", "access", Function(&MCP_ACCESS)),
        prop("argsSchema", "args_schema", Json),
        prop("description", "description", Text),
        prop("handler", "handler", Function(&PROMPT)),
        prop("title", "title", Text),
    ],
));

static MCP_RESOURCE: Kind = Kind::Shape(&shape(
    "McpResource",
    &[
        prop("access", "access", Function(&MCP_ACCESS)),
        prop("description", "description", Text),
        prop("handler", "handler", Function(&RESOURCE)),
        prop("mimeType", "mime_type", Text),
        prop("title", "title", Text),
        prop("uri", "uri", Kind::Uri),
    ],
));

const OAUTH_OWN: Prop = prop("authenticate", "authenticate", Function(&AUTHENTICATE));
static OAUTH_TEXT: Kind = Kind::Always(&OAUTH_RESOURCE);
static OAUTH_FUNCTION: Kind = Function(&OAUTH_RESOURCE);
const OAUTH_ADDRESS: Prop = prop("resource", "resource", Or(&OAUTH_TEXT, &OAUTH_FUNCTION));

pub static BUILTIN_OAUTH: Shape = shape(
    "BuiltinOauth",
    &[
        OAUTH_OWN,
        prop("exchangeToken", "exchange_token", Function(&EXCHANGE_TOKEN)),
        prop("issueToken", "issue_token", Function(&ISSUE_TOKEN)),
        prop("refreshToken", "refresh_token", Function(&REFRESH_TOKEN)),
        OAUTH_ADDRESS,
        prop("type", "", Skip),
    ],
);

static SERVERS: Kind = Kind::Always(&OAUTH_SERVERS);
static SERVERS_FUNCTION: Kind = Function(&OAUTH_SERVERS);

pub static EXTERNAL_OAUTH: Shape = shape(
    "ExternalOauth",
    &[
        OAUTH_OWN,
        prop(
            "authorizationServers",
            "authorization_servers",
            Or(&SERVERS, &SERVERS_FUNCTION),
        ),
        OAUTH_ADDRESS,
        prop("scopes", "scopes", List(&Text)),
        prop("type", "", Skip),
    ],
);

pub struct OfficialPlugin {
    pub slug: &'static str,
    pub function: &'static str,
    pub options: Shape,
}

const fn plugin(
    slug: &'static str,
    function: &'static str,
    name: &'static str,
    props: &'static [Prop],
) -> OfficialPlugin {
    OfficialPlugin {
        slug,
        function,
        options: Shape {
            name,
            new: &[],
            props,
        },
    }
}

pub static PLUGINS: &[OfficialPlugin] = &[
    plugin(
        "@payloadcms/plugin-ecommerce",
        "ecommerce_plugin",
        "EcommerceOptions",
        &[
            prop("access", "access", Kind::Shape(&ACCESS_RULES)),
            prop("addresses", "addresses", Kind::Shape(&ADDRESSES)),
            prop("carts", "carts", Toggle(&CARTS)),
            prop("currencies", "currencies", Kind::Shape(&CURRENCIES)),
            prop(
                "customers",
                "",
                Group(&[prop("slug", "customers_slug", Text)]),
            ),
            prop("inventory", "inventory", Or(&Bool, &Kind::Present)),
            prop("orders", "orders", Toggle(&ORDERS)),
            prop(
                "payments",
                "",
                Group(&[prop(
                    "paymentMethods",
                    "payment_methods",
                    Kind::PaymentMethods,
                )]),
            ),
            prop("products", "products", Toggle(&PRODUCTS)),
            prop("slugMap", "slug_map", Kind::Struct(&SLUGS)),
            prop("transactions", "transactions", Toggle(&TRANSACTIONS)),
        ],
    ),
    plugin(
        "@payloadcms/plugin-form-builder",
        "form_builder_plugin",
        "FormBuilderOptions",
        &[
            prop("beforeEmail", "before_email", Function(&BEFORE_EMAIL)),
            prop("defaultToEmail", "default_to_email", Text),
            prop("fields", "field", Changes(Change::Blocks)),
            prop(
                "formOverrides",
                "form_overrides",
                Changes(Change::Collection("forms")),
            ),
            prop(
                "formSubmissionOverrides",
                "form_submission_overrides",
                Changes(Change::Collection("form-submissions")),
            ),
            prop("handlePayment", "handle_payment", Function(&BEFORE_CHANGE)),
            prop(
                "redirectRelationships",
                "redirect_relationships",
                List(&Text),
            ),
            prop("uploadCollections", "upload_collections", List(&Text)),
        ],
    ),
    plugin(
        "@payloadcms/plugin-import-export",
        "import_export_plugin",
        "ImportExportOptions",
        &[
            prop("batchSize", "batch_size", Int),
            prop(
                "collections",
                "collections",
                List(&Kind::Shape(&TRANSFERRED)),
            ),
            prop("debug", "debug", Bool),
            prop("defaultVersionStatus", "default_version_status", STATUSES),
            prop("exportLimit", "export_limit", Or(&Int, &MOST)),
            prop("importLimit", "import_limit", Or(&Int, &MOST)),
            changes(
                "overrideExportCollection",
                "override_export_collection",
                "exports",
            ),
            changes(
                "overrideImportCollection",
                "override_import_collection",
                "imports",
            ),
        ],
    ),
    plugin(
        "@payloadcms/plugin-mcp",
        "mcp_plugin",
        "McpOptions",
        &[
            prop("access", "access", Function(&MCP_ACCESS)),
            prop("collections", "collection", Entries(&ENTITY)),
            prop("disabled", "disabled", Bool),
            prop("globals", "global", Entries(&ENTITY)),
            prop(
                "hooks",
                "",
                Group(&[prop(
                    "afterToolCall",
                    "after_tool_call",
                    Each(&Function(&AFTER_TOOL_CALL)),
                )]),
            ),
            prop(
                "mcp",
                "",
                Group(&[
                    prop("maxRequestBodySize", "max_request_body_size", Kind::Usize),
                    prop(
                        "serverOptions",
                        "",
                        Group(&[prop("serverInfo", "server_info", Document)]),
                    ),
                    prop("verboseLogs", "verbose_logs", Bool),
                ]),
            ),
            prop("oauth", "oauth", Kind::Oauth),
            prop(
                "overrideGetAuthorizedMCP",
                "override_get_authorized_mcp",
                Function(&AUTHORIZE),
            ),
            prop("prompts", "prompt", Entries(&MCP_PROMPT)),
            prop("resources", "resource", Entries(&MCP_RESOURCE)),
            prop("tools", "tool", Entries(&MCP_TOOL)),
        ],
    ),
    plugin(
        "@payloadcms/plugin-multi-tenant",
        "multi_tenant_plugin",
        "MultiTenantOptions",
        &[
            prop(
                "cleanupAfterTenantDelete",
                "cleanup_after_tenant_delete",
                Bool,
            ),
            prop("collections", "collection", Entries(&TENANT_COLLECTION)),
            prop("debug", "debug", Bool),
            prop("enabled", "enabled", Bool),
            prop(
                "i18n",
                "",
                Group(&[prop("translations", "translation", Entries(&Document))]),
            ),
            prop(
                "tenantField",
                "tenant_field",
                Changes(Change::Field("tenant")),
            ),
            prop("tenantSelectorLabel", "tenant_selector_label", Kind::Label),
            prop(
                "tenantsArrayField",
                "tenants_array_field",
                Kind::Shape(&TENANTS_ARRAY),
            ),
            prop("tenantsSlug", "tenants_slug", Text),
            prop(
                "useTenantsCollectionAccess",
                "use_tenants_collection_access",
                Bool,
            ),
            prop("useTenantsListFilter", "use_tenants_list_filter", Bool),
            prop("useUsersTenantFilter", "use_users_tenant_filter", Bool),
            prop(
                "userHasAccessToAllTenants",
                "user_has_access_to_all_tenants",
                Function(&ALL_TENANTS),
            ),
            prop(
                "usersAccessResultOverride",
                "users_access_result_override",
                Function(&ACCESS_RESULT),
            ),
        ],
    ),
    plugin(
        "@payloadcms/plugin-nested-docs",
        "nested_docs_plugin",
        "NestedDocsOptions",
        &[
            prop("breadcrumbsFieldSlug", "breadcrumbs_field_slug", Text),
            prop("collections", "collections", List(&Text)),
            prop(
                "generateLabel",
                "generate_label",
                Function(&BREADCRUMB_LABEL),
            ),
            prop("generateURL", "generate_url", Function(&BREADCRUMB_URL)),
            prop("overrideAccess", "override_access", Bool),
            prop("parentFieldSlug", "parent_field_slug", Text),
        ],
    ),
    plugin(
        "@payloadcms/plugin-redirects",
        "redirects_plugin",
        "RedirectsOptions",
        &[
            prop("collections", "collections", List(&Text)),
            prop(
                "overrides",
                "overrides",
                Changes(Change::Collection("redirects")),
            ),
            prop(
                "redirectTypeFieldOverride",
                "redirect_type_field_override",
                Changes(Change::Select),
            ),
            prop("redirectTypes", "redirect_types", List(&Text)),
        ],
    ),
    plugin(
        "@payloadcms/plugin-search",
        "search_plugin",
        "SearchOptions",
        &[
            prop("beforeSync", "before_sync", Function(&BEFORE_SYNC)),
            prop("collections", "collections", List(&Text)),
            prop(
                "defaultPriorities",
                "default_priority",
                Changes(Change::Priorities),
            ),
            prop("deleteDrafts", "delete_drafts", Bool),
            prop("localize", "localize", Bool),
            prop("reindexBatchSize", "reindex_batch_size", Int),
            prop(
                "searchOverrides",
                "search_overrides",
                Changes(Change::Collection("search")),
            ),
            prop("skipSync", "skip_sync", Function(&SKIP_SYNC)),
            prop("syncDrafts", "sync_drafts", Bool),
        ],
    ),
    plugin(
        "@payloadcms/plugin-sentry",
        "sentry_plugin",
        "SentryOptions",
        &[
            prop("Sentry", "dsn", Kind::Sentry),
            prop("enabled", "enabled", Bool),
            prop(
                "options",
                "",
                Group(&[
                    prop("captureErrors", "capture_errors", List(&Int)),
                    prop("context", "context", Function(&SENTRY_CONTEXT)),
                    prop("debug", "debug", Bool),
                ]),
            ),
        ],
    ),
    plugin(
        "@payloadcms/plugin-seo",
        "seo_plugin",
        "SeoOptions",
        &[
            prop("collections", "collections", List(&Text)),
            prop("fields", "fields", Changes(Change::Fields("seo"))),
            prop(
                "generateDescription",
                "generate_description",
                Function(&GENERATE),
            ),
            prop("generateImage", "generate_image", Function(&GENERATE_IMAGE)),
            prop("generateTitle", "generate_title", Function(&GENERATE)),
            prop("globals", "globals", List(&Text)),
            prop("interfaceName", "interface_name", Text),
            prop("tabbedUI", "tabbed_ui", Bool),
            prop("uploadsCollection", "uploads_collection", Text),
        ],
    ),
    plugin(
        "@payloadcms/plugin-stripe",
        "stripe_plugin",
        "StripeOptions",
        &[
            prop("isTestKey", "is_test_key", Bool),
            prop("logs", "logs", Bool),
            prop("rest", "rest", Kind::Shape(&REST)),
            prop("stripeSecretKey", "stripe_secret_key", Text),
            prop(
                "stripeWebhooksEndpointSecret",
                "stripe_webhooks_endpoint_secret",
                Text,
            ),
            prop("sync", "sync", List(&Kind::Shape(&SYNC))),
            prop("webhooks", "webhook", Handlers(&STRIPE_WEBHOOK)),
        ],
    ),
];

pub const PLUGIN_NAMES: &[(&str, &[&str])] = &[
    (
        "ecommerce",
        &[
            "AddressesOptions",
            "CartItemMatcherArgs",
            "CartsOptions",
            "ConfirmOrderArgs",
            "Currencies",
            "Currency",
            "EcommerceAccess",
            "EcommerceOptions",
            "InitiatePaymentArgs",
            "OrdersOptions",
            "PaymentAdapter",
            "ProductsOptions",
            "ProductsValidationArgs",
            "Slugs",
            "StripeAdapterOptions",
            "StripeEventArgs",
            "TransactionsOptions",
            "VariantsOptions",
            "amount_field",
            "ecommerce_plugin",
            "stripe_adapter",
        ],
    ),
    (
        "form_builder",
        &[
            "BeforeEmailArgs",
            "FormBuilderOptions",
            "checkbox_block",
            "country_block",
            "date_block",
            "email_block",
            "form_builder_plugin",
            "message_block",
            "number_block",
            "payment_block",
            "radio_block",
            "select_block",
            "state_block",
            "text_block",
            "textarea_block",
        ],
    ),
    (
        "import_export",
        &[
            "ExportBatchArgs",
            "ExportOptions",
            "FieldTransformArgs",
            "Format",
            "ImportBatchArgs",
            "ImportExportCollection",
            "ImportExportField",
            "ImportExportOptions",
            "ImportOptions",
            "ImportedBatchArgs",
            "Limit",
            "LimitArgs",
            "VersionStatus",
            "import_export_plugin",
        ],
    ),
    (
        "mcp",
        &[
            "AfterToolCallArgs",
            "AuthorizeMcpArgs",
            "AuthorizedMcp",
            "BuiltinOauth",
            "ExchangeTokenArgs",
            "ExternalOauth",
            "IssueTokenArgs",
            "McpAccessArgs",
            "McpEntity",
            "McpOptions",
            "McpPrompt",
            "McpResource",
            "McpTool",
            "OauthTokenArgs",
            "OauthTokens",
            "OverrideResponseArgs",
            "PromptArgs",
            "PromptResponse",
            "RefreshTokenArgs",
            "ResourceArgs",
            "ResourceResponse",
            "ToolArgs",
            "ToolResponse",
            "mcp_plugin",
        ],
    ),
    (
        "multi_tenant",
        &[
            "AccessResultArgs",
            "MultiTenantOptions",
            "Tenancy",
            "TenantCollection",
            "TenantFieldOptions",
            "TenantsArrayFieldOptions",
            "get_tenant_access",
            "get_tenant_from_cookie",
            "get_tenant_list_filter",
            "get_user_tenant_ids",
            "multi_tenant_plugin",
            "tenant_field",
            "tenants_array_field",
        ],
    ),
    (
        "nested_docs",
        &["BreadcrumbArgs", "NestedDocsOptions", "nested_docs_plugin"],
    ),
    ("redirects", &["RedirectsOptions", "redirects_plugin"]),
    (
        "search",
        &[
            "BeforeSyncArgs",
            "Priority",
            "SearchOptions",
            "SkipSyncArgs",
            "search_plugin",
        ],
    ),
    (
        "sentry",
        &["SentryContextArgs", "SentryOptions", "sentry_plugin"],
    ),
    (
        "seo",
        &[
            "GenerateArgs",
            "SeoOptions",
            "meta_description_field",
            "meta_image_field",
            "meta_title_field",
            "overview_field",
            "preview_field",
            "seo_plugin",
        ],
    ),
    (
        "stripe",
        &[
            "Stripe",
            "StripeOptions",
            "StripeResource",
            "StripeRest",
            "StripeSync",
            "StripeWebhookArgs",
            "stripe_plugin",
        ],
    ),
];
