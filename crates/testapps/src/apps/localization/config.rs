use cargohold::{
    Access, AccessArgs, BeforeChangeArgs, BeforeOperationArgs, Block, Collection, CollectionAdmin,
    CollectionVersions, Config, Document, Drafts, Error, Field, FieldAccessArgs, FieldHookArgs,
    FieldHookOutput, FilterLocalesArgs, Global, GlobalBeforeValidateArgs, GlobalVersions, Label,
    LocaleConfig, Localization, OperationArgs, Result, SelectOption, TypescriptConfig, UrlArgs,
    array, blocks, checkbox, date, group, json, number, relationship, select, tab, tabs, text,
    unnamed_tab,
};

use crate::apps::localization::collections::{
    all_fields, array, array_with_fallback, blocks, group, locale_validation,
    localized_date_fields, localized_drafts, localized_field_access, localized_query_access,
    localized_within_localized, nested_array, nested_fields, nested_to_array_and_block,
    no_localized_fields, rich_text, tab,
};

// Not ported yet: localization/config.ts:83
//
// ({ data }: { data?: Record<string, unknown> }) => {
//   return typeof data?._status === 'undefined'
// }
fn prevent_publication_status_change(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("localization/config.ts:83"))
}

fn localized_publication_fields() -> Vec<Field> {
    vec![title()]
}

fn title() -> Field {
    text("title").localized().into()
}

fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().list_searchable_fields(["name"]))
        .auth(true)
        .field(text("name").label(Label::languages([("en", "Full name")])))
        .field(relationship("relation", "localized-posts"))
        .versions(false)
}

fn localized_posts() -> Collection {
    Collection::new("localized-posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .frontend_url(localized_posts_frontend_url)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(
            text("title")
                .index()
                .label(Label::languages([("en", "Full title")]))
                .localized(),
        )
        .field(text("description"))
        .field(text("localizedDescription").localized())
        .field(checkbox("localizedCheckbox").localized())
        .field(relationship("children", "localized-posts").has_many(true))
        .field(group("group").field(text("children")))
        .field(text("unique").localized().unique())
        .versions(false)
}

// Not ported yet: localization/config.ts:139
//
// ({ doc }) => (doc.title ? `/posts/${doc.title}` : null)
fn localized_posts_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("localization/config.ts:139"))
}

fn localized_required() -> Collection {
    Collection::new("localized-required")
        .field(text("title").localized().required())
        .field(
            tabs()
                .tab(unnamed_tab("SEO").field(text("seoTitle").localized().unique()))
                .tab(
                    unnamed_tab("Main Nav").field(
                        group("nav").field(
                            blocks("layout")
                                .block(text_block())
                                .block(number_block())
                                .localized()
                                .required(),
                        ),
                    ),
                )
                .tab(
                    tab("myTab").field(text("text")).field(
                        group("group")
                            .field(array("nestedArray2").field(text("nestedText")))
                            .field(text("nestedText"))
                            .localized(),
                    ),
                ),
        )
        .versions(false)
}

fn text_block() -> Block {
    Block::new("text").field(text("text")).field(
        array("nestedArray").field(text("text")).field(
            array("l2").field(array("l3").field(array("l4").field(text("superNestedText")))),
        ),
    )
}

fn number_block() -> Block {
    Block::new("number").field(number("number"))
}

fn with_localized_relationship() -> Collection {
    Collection::new("with-localized-relationship")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(relationship("localizedRelationship", "localized-posts"))
        .field(relationship("localizedRelationHasManyField", "localized-posts").has_many(true))
        .field(relationship(
            "localizedRelationMultiRelationTo",
            ["localized-posts", "cannot-create-default-locale"],
        ))
        .field(
            relationship(
                "localizedRelationMultiRelationToHasMany",
                ["localized-posts", "cannot-create-default-locale"],
            )
            .has_many(true),
        )
        .versions(false)
}

fn relationship_localized() -> Collection {
    Collection::new("relationship-localized")
        .field(relationship("relationship", "localized-posts").localized())
        .field(
            relationship("relationshipHasMany", "localized-posts")
                .has_many(true)
                .localized(),
        )
        .field(
            relationship(
                "relationMultiRelationTo",
                ["localized-posts", "cannot-create-default-locale"],
            )
            .localized(),
        )
        .field(
            relationship(
                "relationMultiRelationToHasMany",
                ["localized-posts", "cannot-create-default-locale"],
            )
            .has_many(true)
            .localized(),
        )
        .field(
            array("arrayField")
                .field(relationship("nestedRelation", "localized-posts").label("Nested Relation"))
                .label("Array Field")
                .localized(),
        )
        .versions(false)
}

fn cannot_create_default_locale() -> Collection {
    Collection::new("cannot-create-default-locale")
        .create_access(cannot_create_default_locale_create_access)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("name"))
        .versions(false)
}

// Not ported yet: localization/config.ts:402
//
// ({ req }) => req.locale !== defaultLocale
fn cannot_create_default_locale_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("localization/config.ts:402"))
}

fn locale_restricted() -> Collection {
    Collection::new("locale-restricted")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(locale_restricted_update_access)
        .field(text("title").localized())
        .versions(false)
}

// Not ported yet: localization/config.ts:416
//
// ({ req }) => req.locale === spanishLocale
fn locale_restricted_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("localization/config.ts:416"))
}

fn localized_sort() -> Collection {
    Collection::new("localized-sort")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title").index().localized())
        .field(date("date").localized())
        .versions(false)
}

fn blocks_same_name() -> Collection {
    Collection::new("blocks-same-name")
        .field(blocks("blocks").block(block_first()).block(block_second()))
        .versions(false)
}

fn block_first() -> Block {
    Block::new("block_first").field(text("title").localized())
}

fn block_second() -> Block {
    Block::new("block_second").field(text("title").localized())
}

fn publication_access() -> Collection {
    Collection::new("publication-access")
        .create_access(prevent_publication_status_change)
        .update_access(prevent_publication_status_change)
        .field(title())
        .versions(CollectionVersions::new().drafts(true))
}

fn publication_field_access() -> Collection {
    Collection::new("publication-field-access")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .fields(
            [
                localized_publication_fields(),
                vec![
                    text("sharedText").into(),
                    select("_status", Vec::<SelectOption>::new())
                        .create_access(|_| false)
                        .update_access(status_update_access)
                        .before_validate(status_before_validate)
                        .into(),
                ],
            ]
            .concat(),
        )
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:503
//
// ({ data, doc, req }) =>
// Boolean(req.context.comparePublicationStatus && data?._status === doc?._status)
fn status_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("localization/config.ts:503"))
}

// Not ported yet: localization/config.ts:508
//
// ({ context, previousValue, value }) => {
//   if (context.validatePublicationStatus && value !== previousValue) {
//     throw new Error('Publication status validation is not allowed')
//   }
//
//   return value
// }
fn status_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("localization/config.ts:508"))
}

fn publication_before_operation() -> Collection {
    Collection::new("publication-before-operation")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(title())
        .before_operation(publication_before_operation_before_operation)
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:531
//
// ({ args }) => {
//   if (args.data?._status === 'published') {
//     throw new Error('Publication is not allowed in beforeOperation')
//   }
//
//   return args
// }
fn publication_before_operation_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("localization/config.ts:531"))
}

fn publication_async_field_hook() -> Collection {
    Collection::new("publication-async-field-hook")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title").before_change(title_before_change).localized())
        .before_operation(publication_async_field_hook_before_operation)
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:552
//
// async ({ context, siblingData }) => {
//   if (context.removePublicationIntent) {
//     await new Promise((resolve) => setTimeout(resolve, 25))
//     delete siblingData._status
//   }
// }
fn title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("localization/config.ts:552"))
}

// Not ported yet: localization/config.ts:566
//
// ({ args, context }) => {
//   if (context.saveAsDraft) {
//     args.draft = true
//     args.publishAllLocales = false
//   }
//
//   return args
// }
fn publication_async_field_hook_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("localization/config.ts:566"))
}

fn publication_hook() -> Collection {
    Collection::new("publication-hook")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(title())
        .before_change(publication_hook_before_change)
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:586
//
// ({ context, data, operation, originalDoc }) => {
//   if (
//     !context.seedPublicationStatus &&
//     operation === 'update' &&
//     data?._status &&
//     data._status !== originalDoc?._status
//   ) {
//     throw new Error('Publication status changes are not allowed')
//   }
//
//   return data
// }
fn publication_hook_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("localization/config.ts:586"))
}

fn localized_status_shared_global() -> Global {
    Global::new("localized-status-shared-global")
        .field(text("localizedText").localized())
        .field(text("sharedText"))
        .field(text("hiddenSharedText").hidden())
        .field(
            array("sharedRows")
                .field(text("localizedText").localized())
                .field(text("sharedText")),
        )
        .field(blocks("sharedBlocks").block(shared_text_block()))
        .versions(GlobalVersions::new().drafts(Drafts::new().localize_status(true)))
}

fn shared_text_block() -> Block {
    Block::new("sharedTextBlock")
        .field(text("localizedText").localized())
        .field(text("sharedText"))
}

fn locale_validation_global() -> Global {
    Global::new("locale-validation-global")
        .field(text("confirmation").localized())
        .field(
            text("matchingText")
                .localized()
                .validate(locale_validation::validate_matching_text),
        )
        .field(json("sharedJSON"))
        .field(json("localizedJSON").localized())
        .field(
            text("jsonText")
                .localized()
                .validate(locale_validation::json_text_validate),
        )
        .field(
            text("arrayText")
                .localized()
                .validate(locale_validation::array_text_validate),
        )
        .field(
            tabs()
                .tab(tab("settings").field(array("rows").field(text("confirmation").localized()))),
        )
        .field(blocks("layout").block("locale-validation-block"))
        .versions(false)
}

fn global_array() -> Global {
    Global::new("global-array")
        .field(array("array").field(text("text").localized()))
        .versions(false)
}

fn global_text() -> Global {
    Global::new("global-text")
        .field(text("text").localized())
        .field(
            text("localizedTextWithLength")
                .localized()
                .max_length(20)
                .min_length(5),
        )
        .versions(false)
}

fn global_drafts() -> Global {
    Global::new("global-drafts")
        .field(text("text").localized())
        .versions(GlobalVersions::new().drafts(true))
}

fn publication_access_global() -> Global {
    Global::new("publication-access-global")
        .update_access(prevent_publication_status_change)
        .field(title())
        .versions(GlobalVersions::new().drafts(true))
}

fn publication_before_operation_global() -> Global {
    Global::new("publication-before-operation-global")
        .update_access(|_| true)
        .field(title())
        .before_operation(publication_before_operation_global_before_operation)
        .versions(GlobalVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:722
//
// ({ args }) => {
//   if (args.data?._status === 'published') {
//     throw new Error('Publication is not allowed in beforeOperation')
//   }
//
//   return args
// }
fn publication_before_operation_global_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("localization/config.ts:722"))
}

fn publication_sanitize_global() -> Global {
    Global::new("publication-sanitize-global")
        .update_access(|_| true)
        .field(title())
        .before_operation(publication_sanitize_global_before_operation)
        .versions(GlobalVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:743
//
// ({ args, context }) => {
//   if (context.sanitizePublicationIntent && args.data?._status === 'published') {
//     delete args.data._status
//     args.publishAllLocales = false
//   }
//
//   return args
// }
fn publication_sanitize_global_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("localization/config.ts:743"))
}

fn publication_field_access_global() -> Global {
    Global::new("publication-field-access-global")
        .update_access(|_| true)
        .fields(
            [
                localized_publication_fields(),
                vec![
                    text("sharedText").into(),
                    select("_status", Vec::<SelectOption>::new())
                        .create_access(|_| false)
                        .update_access(publication_field_access_global_status_update_access)
                        .before_validate(publication_field_access_global_status_before_validate)
                        .into(),
                ],
            ]
            .concat(),
        )
        .versions(GlobalVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:769
//
// ({ data, doc, req }) =>
// Boolean(req.context.comparePublicationStatus && data?._status === doc?._status)
fn publication_field_access_global_status_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("localization/config.ts:769"))
}

// Not ported yet: localization/config.ts:774
//
// ({ context, previousValue, value }) => {
//   if (context.validatePublicationStatus && value !== previousValue) {
//     throw new Error('Publication status validation is not allowed')
//   }
//
//   return value
// }
fn publication_field_access_global_status_before_validate(
    _: FieldHookArgs,
) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("localization/config.ts:774"))
}

fn publication_hook_global() -> Global {
    Global::new("publication-hook-global")
        .update_access(|_| true)
        .field(title())
        .before_change(publication_hook_global_before_change)
        .versions(GlobalVersions::new().drafts(true))
}

// Not ported yet: localization/config.ts:799
//
// ({ context, data, originalDoc }) => {
//   if (
//     !context.seedPublicationStatus &&
//     data?._status &&
//     data._status !== originalDoc?._status
//   ) {
//     throw new Error('Publication status changes are not allowed')
//   }
//
//   return data
// }
fn publication_hook_global_before_change(_: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("localization/config.ts:799"))
}

// Not ported yet: localization/config.ts:820
//
// ({ locales }) => {
//   return locales.filter((locale) => locale.code !== 'xx')
// }
fn filter_available_locales(_: FilterLocalesArgs) -> Result<Vec<LocaleConfig>> {
    Err(Error::not_implemented("localization/config.ts:820"))
}

pub fn config(config: Config) -> Config {
    config
        .block(locale_validation::locale_validation_block())
        .collection(rich_text::rich_text_collection())
        .collection(blocks::blocks_collection())
        .collection(nested_array::nested_array())
        .collection(nested_fields::nested_fields())
        .collection(localized_drafts::localized_drafts())
        .collection(localized_field_access::localized_field_access())
        .collection(localized_query_access::localized_query_targets())
        .collection(localized_query_access::localized_query_references())
        .collection(localized_date_fields::localized_date_fields())
        .collection(all_fields::all_fields_localized())
        .collection(locale_validation::locale_validation())
        .collection(users())
        .collection(localized_posts())
        .collection(no_localized_fields::no_localized_fields_collection())
        .collection(array::array_collection())
        .collection(localized_required())
        .collection(with_localized_relationship())
        .collection(relationship_localized())
        .collection(cannot_create_default_locale())
        .collection(locale_restricted())
        .collection(nested_to_array_and_block::nested_to_array_and_block())
        .collection(group::groups())
        .collection(tab::tabs_collection())
        .collection(localized_sort())
        .collection(blocks_same_name())
        .collection(localized_within_localized::localized_within_localized())
        .collection(array_with_fallback::array_with_fallback_collection())
        .collection(publication_access())
        .collection(publication_field_access())
        .collection(publication_before_operation())
        .collection(publication_async_field_hook())
        .collection(publication_hook())
        .global(localized_status_shared_global())
        .global(locale_validation_global())
        .global(global_array())
        .global(global_text())
        .global(global_drafts())
        .global(publication_access_global())
        .global(publication_before_operation_global())
        .global(publication_sanitize_global())
        .global(publication_field_access_global())
        .global(publication_hook_global())
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("xx", "FILTERED"),
                    LocaleConfig::new(
                        "en",
                        Label::languages([("de", "Englisch"), ("en", "English"), ("es", "Inglés")]),
                    )
                    .rtl(false),
                    LocaleConfig::new(
                        "es",
                        Label::languages([
                            ("de", "Spanisch"),
                            ("en", "Spanish"),
                            ("es", "Español"),
                        ]),
                    )
                    .rtl(false),
                    LocaleConfig::new(
                        "pt",
                        Label::languages([
                            ("de", "Portugiesisch"),
                            ("en", "Portuguese"),
                            ("es", "Portugués"),
                        ]),
                    )
                    .fallback_locale(["es"]),
                    LocaleConfig::new(
                        "ar",
                        Label::languages([("de", "Arabisch"), ("en", "Arabic"), ("es", "Árabe")]),
                    )
                    .rtl(true),
                    LocaleConfig::new(
                        "hu",
                        Label::languages([
                            ("de", "Ungarische"),
                            ("en", "Hungarian"),
                            ("es", "Húngaro"),
                        ]),
                    )
                    .rtl(false),
                ],
                "en",
            )
            .fallback(true)
            .filter_available_locales(filter_available_locales),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
