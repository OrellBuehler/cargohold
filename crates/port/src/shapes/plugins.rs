use super::{
    BEFORE_CHANGE, Change, Kind, List, Prop, Shape, Signature, Text, asynchronous, prop,
    synchronous,
};
use Kind::{Bool, Changes, Function, Int};

pub static PRIORITY: Signature = asynchronous("Document", "Value");
static BEFORE_EMAIL: Signature = asynchronous("BeforeEmailArgs", "Emails");
static BEFORE_SYNC: Signature = asynchronous("BeforeSyncArgs", "Option<Document>");
static BREADCRUMB: Signature = synchronous("BreadcrumbArgs", "String", "String::new()");
static GENERATE: Signature = asynchronous("GenerateArgs", "String");
static GENERATE_IMAGE: Signature = asynchronous("GenerateArgs", "Value");
static SKIP_SYNC: Signature = asynchronous("SkipSyncArgs", "bool");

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
        "@payloadcms/plugin-nested-docs",
        "nested_docs_plugin",
        "NestedDocsOptions",
        &[
            prop("breadcrumbsFieldSlug", "breadcrumbs_field_slug", Text),
            prop("collections", "collections", List(&Text)),
            prop("generateLabel", "generate_label", Function(&BREADCRUMB)),
            prop("generateURL", "generate_url", Function(&BREADCRUMB)),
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
];

pub const PLUGIN_NAMES: &[(&str, &[&str])] = &[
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
];
