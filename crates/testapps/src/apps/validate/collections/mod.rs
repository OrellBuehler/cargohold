pub mod input_schema;

use cargohold::{
    Access, AccessArgs, Auth, BeforeChangeArgs, BeforeValidateArgs, Block, Collection,
    CollectionVersions, CompoundIndex, DisabledIn, Document, Drafts, Error, FieldAccessArgs,
    FieldAdmin, FieldHookArgs, FieldHookOutput, GraphqlCollection, I18n, Label, LoginWithUsername,
    Result, Upload, ValidateArgs, Validity, array, blocks, checkbox, join, json, point,
    relationship, rich_text, select, text,
};

use crate::apps::{
    authorship::config,
    validate::{shared, write_safety},
};

// Not ported yet: block_rich_text: editor (lexicalEditor), validate/collections.ts:158
pub fn validation_collection() -> Collection {
    Collection::new("validation-items")
        .create_access(validation_items_create_access)
        .delete_access(validation_items_delete_access)
        .read_access(validation_items_read_access)
        .update_access(validation_items_update_access)
        .validate_access(validation_items_validate_access)
        .authorship(false)
        .db_name("validate_items")
        .field(
            text("title")
                .before_change(title_before_change)
                .before_validate(title_before_validate)
                .localized()
                .required()
                .validate(title_validate),
        )
        .field(rich_text("blockRichText"))
        .field(text("summary").required())
        .field(text("localeSensitiveValue").validate(locale_sensitive_value_validate))
        .field(text("status").default_value("draft").required())
        .field(text("transactionMarker"))
        .field(point("location").validate(location_validate))
        .field(
            text("afterReadValue")
                .after_read(after_read_value_after_read)
                .validate(shared::validate_after_read_previous_value),
        )
        .field(
            blocks("hookReplacedBlocks")
                .block(shared_validation_block())
                .block(localized_validation_block()),
        )
        .field(select(
            "writeAttempt",
            [
                "create",
                "delete",
                "deleteMany",
                "forgotPassword",
                "jobsHandleSchedules",
                "jobsQueue",
                "login",
                "logout",
                "refresh",
                "resetPassword",
                "restoreGlobalVersion",
                "restoreVersion",
                "update",
                "updateGlobal",
                "updateMany",
                "upload",
                "verifyEmail",
                "version",
            ],
        ))
        .field(text("targetID"))
        .field(relationship(
            "emptyCollectionRelation",
            "validation-empty-items",
        ))
        .field(json("user"))
        .field(json("req"))
        .field(json("context"))
        .field(checkbox("overrideAccess"))
        .field(text("operation"))
        .before_change(validation_items_before_change)
        .before_change(write_safety::run_write_attempt)
        .before_validate(validation_items_before_validate)
        .versions(false)
}

// Not ported yet: validate/collections.ts:78
//
// ({ req }) => {
//   recordPermissionOperation({ operation: 'create', req })
//   return true
// }
fn validation_items_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:78"))
}

// Not ported yet: validate/collections.ts:82
//
// ({ req }) => {
//   recordPermissionOperation({ operation: 'delete', req })
//   return true
// }
fn validation_items_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:82"))
}

// Not ported yet: validate/collections.ts:86
//
// ({ req }) => {
//   recordPermissionOperation({ operation: 'read', req })
//   return true
// }
fn validation_items_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:86"))
}

// Not ported yet: validate/collections.ts:90
//
// ({ req }) => {
//   recordPermissionOperation({ operation: 'update', req })
//   return true
// }
fn validation_items_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:90"))
}

// Not ported yet: validate/collections.ts:94
//
// async ({ data, req }) => {
//   accessEvents.push('collection')
//   const hasValidationOperation = recordPermissionOperation({ operation: 'validate', req })
//   await recordAndMutateIsolationState({ data, req, source: 'collection' })
//   return hasValidationOperation && req.context.denyValidationAccess !== true
// }
fn validation_items_validate_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:94"))
}

// Not ported yet: validate/collections.ts:109
//
// ({ context, operation, req, value }) => {
//   recordHook({
//     context,
//     hook: 'fieldBeforeChange',
//     operation,
//     requestOperation: req.operation,
//   })
//   return value
// }
fn title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:109"))
}

// Not ported yet: validate/collections.ts:120
//
// ({ context, operation, req, value }) => {
//   recordHook({
//     context,
//     hook: 'fieldBeforeValidate',
//     operation,
//     requestOperation: req.operation,
//   })
//
//   if (context.throwFieldValidationError === true) {
//     throw new ValidationError(
//       {
//         collection: validationCollectionSlug,
//         errors: [{ message: 'Collection field validation failure', path: 'title' }],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   return value
// }
fn title_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:120"))
}

// Not ported yet: validate/collections.ts:145
//
// (value, { operation, req }) => {
//   recordHook({
//     context: req.context,
//     hook: 'fieldValidate',
//     operation,
//     requestOperation: req.operation,
//   })
//   return typeof value === 'string' && value.length > 0 ? true : 'Title is required'
// }
fn title_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:145"))
}

// Not ported yet: validate/collections.ts:170
//
// (value, { req }) =>
// value && req.context.failNonLocalizedFieldForLocale === req.locale
//   ? 'The shared value is invalid for this locale'
//   : true
fn locale_sensitive_value_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:170"))
}

// Not ported yet: validate/collections.ts:188
//
// (value) =>
// value === undefined || (Array.isArray(value) && value.length === 2)
//   ? true
//   : 'Location must use the public point tuple representation'
fn location_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:188"))
}

// Not ported yet: validate/collections.ts:198
//
// ({ value }) =>
// typeof value === 'string' && !value.startsWith('after-read:')
//   ? `after-read:${value}`
//   : value
fn after_read_value_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:198"))
}

fn shared_validation_block() -> Block {
    Block::new("sharedValidationBlock").field(text("value"))
}

fn localized_validation_block() -> Block {
    Block::new("localizedValidationBlock").field(text("value").localized().required())
}

// Not ported yet: validate/collections.ts:288
//
// ({ context, data, operation, req }) => {
//   recordHook({
//     context,
//     hook: 'collectionBeforeChange',
//     operation,
//     requestOperation: req.operation,
//   })
//
//   if (req.context.throwValidationHook === true) {
//     throw new Error('collection validation hook failure')
//   }
//
//   if (req.context.throwValidationErrorHook === true) {
//     throw new ValidationError(
//       {
//         collection: validationCollectionSlug,
//         errors: [{ message: 'Collection hook validation failure', path: 'title' }],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   if (req.context.throwMultipleValidationErrors === true) {
//     throw new ValidationError(
//       {
//         collection: validationCollectionSlug,
//         errors: [
//           { message: 'Summary failed the first check', path: 'summary' },
//           { message: 'Summary failed the second check', path: 'summary' },
//         ],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   if (operation === 'validate' && req.context.replaceSharedBlockWithLocalizedBlock === true) {
//     return {
//       ...data,
//       hookReplacedBlocks: [
//         {
//           blockType: 'localizedValidationBlock',
//           value: '',
//         },
//       ],
//     }
//   }
//
//   return data
// }
fn validation_items_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/collections.ts:288"))
}

// Not ported yet: validate/collections.ts:342
//
// async ({ context, data, operation, req }) => {
//   recordGraphQLValidationTransaction({ data, req, source: 'collection' })
//   recordHook({
//     context,
//     hook: 'collectionBeforeValidate',
//     operation,
//     requestOperation: req.operation,
//   })
//
//   await trackLocalePass({ req })
//
//   return data
// }
fn validation_items_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/collections.ts:342"))
}

pub fn validation_fallback_collection() -> Collection {
    Collection::new("validation-fallback-items")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(validation_fallback_items_update_access)
        .field(text("title").required())
        .field(
            text("updateProtected")
                .update_access(update_protected_update_access)
                .validate(update_protected_validate),
        )
        .field(
            text("explicitlyValidated")
                .update_access(|_| false)
                .validate_access(|_| true)
                .validate(explicitly_validated_validate),
        )
}

// Not ported yet: validate/collections.ts:365
//
// ({ req }) => {
//   fallbackAccessEvents.push({
//     operation: req.operation,
//     source: 'collection',
//   })
//
//   if (req.operation === 'validate' && req.context.requireValidationUser === true) {
//     return Boolean(req.user)
//   }
//
//   return req.operation !== 'validate'
//     ? true
//     : req.payloadAPI === 'REST' || req.context.allowUpdateFallback === true
// }
fn validation_fallback_items_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:365"))
}

// Not ported yet: validate/collections.ts:390
//
// ({ req }) => {
//   fallbackAccessEvents.push({
//     operation: req.operation,
//     source: 'field',
//   })
//
//   return req.context.allowFieldUpdateFallback === true
// }
fn update_protected_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("validate/collections.ts:390"))
}

// Not ported yet: validate/collections.ts:399
//
// (value) =>
// value === undefined || value === 'valid' ? true : 'Update-protected field is invalid'
fn update_protected_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:399"))
}

// Not ported yet: validate/collections.ts:409
//
// (value) =>
// value === undefined || value === 'valid' ? true : 'Explicitly validated field is invalid'
fn explicitly_validated_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:409"))
}

pub fn validation_where_collection() -> Collection {
    Collection::new("validation-where-items")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(validation_where_items_update_access)
        .field(text("title").required())
        .field(text("scope").required())
        .before_validate(validation_where_items_before_validate)
        .versions(CollectionVersions::new().drafts(Drafts::new().validate(false)))
}

// Not ported yet: validate/collections.ts:420
//
// ({ req }) => {
//   fallbackAccessEvents.push({
//     operation: req.operation,
//     source: 'collection',
//   })
//
//   const validationScope = req.context.validationScope
//
//   if (req.operation !== 'validate') {
//     return true
//   }
//
//   return typeof validationScope === 'string'
//     ? {
//         scope: {
//           equals: validationScope,
//         },
//       }
//     : false
// }
fn validation_where_items_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:420"))
}

// Not ported yet: validate/collections.ts:455
//
// ({ context, operation, req }) => {
//   recordHook({
//     context,
//     hook: 'whereCollectionBeforeValidate',
//     operation,
//     requestOperation: req.operation,
//   })
// }
fn validation_where_items_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/collections.ts:455"))
}

pub fn publish_collection() -> Collection {
    Collection::new("validation-publish-items")
        .update_access(|_| true)
        .validate_access(|_| true)
        .db_name("publish_items")
        .field(
            text("title")
                .validate_access(title_validate_access)
                .after_read(title_after_read)
                .before_change(validation_publish_items_title_before_change)
                .localized()
                .required()
                .validate(validation_publish_items_title_validate),
        )
        .field(
            array("localizedArray")
                .field(text("value").required())
                .localized()
                .min_rows(1)
                .required(),
        )
        .field(
            array("nestedLocalizedArray")
                .field(text("value").localized().required())
                .before_validate(nested_localized_array_before_validate),
        )
        .field(
            blocks("localizedBlocks")
                .block(validation_block())
                .localized()
                .min_rows(1)
                .required(),
        )
        .before_validate(validation_publish_items_before_validate)
        .trash(true)
        .versions(
            CollectionVersions::new().drafts(Drafts::new().schedule_publish(true).validate(false)),
        )
}

// Not ported yet: validate/collections.ts:484
//
// ({ req }) => req.context.denyPublishFieldValidation !== true
fn title_validate_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("validate/collections.ts:484"))
}

// Not ported yet: validate/collections.ts:488
//
// ({ context, operation, req, value }) => {
//   if (context.trackPublishAfterRead === true) {
//     recordHook({
//       context,
//       hook: 'publishTitleAfterRead',
//       operation,
//       requestOperation: req.operation,
//     })
//   }
//
//   return value
// }
fn title_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:488"))
}

// Not ported yet: validate/collections.ts:502
//
// ({ context, operation, req, value }) => {
//   if (context.trackPublishBeforeChange === true) {
//     recordHook({
//       context,
//       hook: 'publishTitleBeforeChange',
//       operation,
//       requestOperation: req.operation,
//     })
//   }
//
//   return value
// }
fn validation_publish_items_title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:502"))
}

// Not ported yet: validate/collections.ts:518
//
// (value, { data, operation }) => {
//   if (
//     data?._status === 'published' &&
//     operation === 'update' &&
//     value === 'reject only during update validation'
//   ) {
//     return 'The title is invalid during an update'
//   }
//
//   return typeof value === 'string' && value.length > 0 ? true : 'Title is required'
// }
fn validation_publish_items_title_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:518"))
}

// Not ported yet: validate/collections.ts:557
//
// ({ context, req, value }) => {
//   if (context.throwStoredNestedLocalizedArrayValidationError === true) {
//     throw new ValidationError(
//       {
//         collection: publishCollectionSlug,
//         errors: [
//           {
//             message: 'Stored nested localized field validation failure',
//             path: 'nestedLocalizedArray.0.value',
//           },
//         ],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   return value
// }
fn nested_localized_array_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:557"))
}

fn validation_block() -> Block {
    Block::new("validationBlock").field(text("value").required())
}

// Not ported yet: validate/collections.ts:601
//
// ({ data, req }) => {
//   if (data?._status === 'published' && data?.title === 'throw scheduled validation error') {
//     throw new ValidationError(
//       {
//         errors: [
//           {
//             locale: req.locale ?? undefined,
//             message: 'Scheduled validation hook rejected the title',
//             path: 'title',
//           },
//         ],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   if (data?._status === 'published' && data?.title === 'throw transient scheduled error') {
//     throw new Error('transient scheduled validation error')
//   }
//
//   return data
// }
fn validation_publish_items_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/collections.ts:601"))
}

pub fn default_draft_publish_collection() -> Collection {
    Collection::new("default-draft-publish-items")
        .update_access(|_| true)
        .db_name("default_draft")
        .field(
            blocks("layout")
                .block("default-draft-validation-block")
                .min_rows(1)
                .required(),
        )
        .versions(CollectionVersions::new().drafts(true))
}

pub fn default_draft_publish_upload_collection() -> Collection {
    Collection::new("default-draft-publish-uploads")
        .update_access(|_| true)
        .db_name("default_upload")
        .field(
            blocks("layout")
                .block("default-draft-validation-block")
                .min_rows(1)
                .required(),
        )
        .upload(Upload::new().static_dir("validation-uploads"))
        .versions(CollectionVersions::new().drafts(true))
}

pub fn validation_custom_buttons_collection() -> Collection {
    Collection::new("validation-custom-buttons-items")
        .validate_access(validation_custom_buttons_items_validate_access)
        .field(text("title").localized().required())
        .field(text("summary").required())
        .before_validate(validation_custom_buttons_items_before_validate)
        .versions(CollectionVersions::new().drafts(Drafts::new().validate(false)))
}

// Not ported yet: validate/collections.ts:681
//
// ({ data, req }) => {
//   if (!req.user) {
//     return false
//   }
//
//   if (req.method === 'POST' && data?.title === validationRequestFailureTitle) {
//     throw new ValidationError(
//       {
//         errors: [
//           {
//             label: { en: 'Request failure title' },
//             message: 'The validation request failed.',
//             path: 'title',
//           },
//         ],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   return true
// }
fn validation_custom_buttons_items_validate_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/collections.ts:681"))
}

// Not ported yet: validate/collections.ts:720
//
// ({ data, operation, req }) => {
//   if (operation === 'validate' && data?.title === validationTranslatedLabelTitle) {
//     throw new ValidationError(
//       {
//         errors: [
//           {
//             label: {
//               de: 'Übersetzter Titel',
//               en: 'Translated title',
//             },
//             message: 'The translated title is invalid.',
//             path: 'title',
//           },
//         ],
//         req,
//       },
//       req.t,
//     )
//   }
//
//   return data
// }
fn validation_custom_buttons_items_before_validate(
    _: BeforeValidateArgs,
) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/collections.ts:720"))
}

pub fn validation_denied_collection() -> Collection {
    Collection::new("validation-denied-items")
        .create_access(|_| true)
        .validate_access(|_| false)
        .field(text("title").localized())
        .versions(CollectionVersions::new().drafts(Drafts::new().validate(false)))
}

// Not ported yet: label of a package
//
// ({t})=>t("general:createdBy")
fn created_by_label(_: I18n) -> String {
    String::new()
}

// Not ported yet: create of a package
//
// ()=>false
fn created_by_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("create of a package"))
}

// Not ported yet: update of a package
//
// ()=>false
fn created_by_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("update of a package"))
}

// Not ported yet:  of a package
//
// ({context,siblingData})=>{const submitted=getSubmittedAuthorship(context)??{};submitted[fieldName]=siblingData[fieldName]!==void 0;context[SUBMITTED_AUTHORSHIP_CONTEXT_KEY]=submitted;return void 0}
fn created_by_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(" of a package"))
}

pub fn validation_non_localized_collection() -> Collection {
    Collection::new("validation-non-localized-items")
        .field(text("title"))
        .field(
            relationship("createdBy", [])
                .label(Label::new(created_by_label))
                .max_depth(1)
                .required()
                .create_access(created_by_create_access)
                .update_access(created_by_update_access)
                .admin(
                    FieldAdmin::new()
                        .disabled(DisabledIn {
                            bulk_edit: Some(true),
                            ..DisabledIn::default()
                        })
                        .hidden(true),
                )
                .before_change(config::created_by_before_change)
                .before_duplicate(config::created_by_before_duplicate)
                .before_validate(created_by_before_validate),
        )
}

pub fn validation_auth_collection() -> Collection {
    Collection::new("validation-auth-items").auth(
        Auth::new()
            .login_with_username(LoginWithUsername {
                allow_email_login: true,
                require_email: false,
                require_username: false,
            })
            .use_api_key(true),
    )
}

pub fn validation_custom_id_collection() -> Collection {
    Collection::new("validation-custom-id-items")
        .field(text("id").validate(id_validate))
        .graphql(GraphqlCollection {
            plural_name: Some("ValidationCustomIDItems".into()),
            singular_name: Some("ValidationCustomIDItem".into()),
            ..GraphqlCollection::default()
        })
        .timestamps(false)
        .versions(false)
}

// Not ported yet: validate/collections.ts:805
//
// (value) =>
// value === 'candidate-custom-id' ? true : 'The custom ID does not match the candidate'
fn id_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/collections.ts:805"))
}

pub fn validation_empty_collection() -> Collection {
    Collection::new("validation-empty-items")
        .field(join(
            "relatedValidationItems",
            "validation-items",
            "emptyCollectionRelation",
        ))
        .graphql(GraphqlCollection {
            plural_name: Some("ValidationEmptyItems".into()),
            singular_name: Some("ValidationEmptyItem".into()),
            ..GraphqlCollection::default()
        })
        .timestamps(false)
        .versions(false)
}

pub fn validation_unique_collection() -> Collection {
    Collection::new("validation-unique-items")
        .field(
            text("uniqueValue")
                .before_change(unique_value_before_change)
                .unique(),
        )
        .field(text("localizedUniqueValue").localized().unique())
        .field(text("compoundScope"))
        .field(text("compoundValue"))
        .index(
            CompoundIndex::new()
                .fields(["compoundScope", "compoundValue"])
                .unique(true),
        )
        .trash(true)
        .versions(false)
}

// Not ported yet: validate/collections.ts:842
//
// ({ value }) => (typeof value === 'string' ? value.trim() : value)
fn unique_value_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/collections.ts:842"))
}
