pub mod input_schema;

use cargohold::{
    Access, AccessArgs, Api, Auth, BeforeChangeArgs, BeforeValidateArgs, Block, Collection,
    CollectionVersions, CompoundIndex, Document, Drafts, Error, FieldAccessArgs, FieldHookArgs,
    FieldOperation, GraphqlCollection, Locale, LoginWithUsername, Operation, Result, Upload,
    ValidateArgs, Validity, Value, array, blocks, checkbox, field, join,
    js::{Append, Assign, Js},
    json, point, relationship, rich_text,
    richtext::{blocks_feature, lexical},
    select, text,
};
use cargohold_fields::created_by;
use http::Method;

use crate::apps::validate::{events, shared, shared::is_on, write_safety};

fn nested_field_validate_block() -> Block {
    Block::new("nestedFieldValidateBlock").field(
        text("value")
            .before_change(value_before_change)
            .validate(value_validate),
    )
}

fn value_before_change(args: FieldHookArgs) -> Option<Value> {
    let mut hook_events = events::lock_hook_events();
    hook_events.append(
        Document::new()
            .with("context", args.req.context.to_document())
            .with("hook", "nestedBlockFieldBeforeChange")
            .with("operation", args.operation)
            .with("requestOperation", args.req.operation),
    );
    args.value
}

fn value_validate(args: ValidateArgs) -> Validity {
    let mut hook_events = events::lock_hook_events();
    hook_events.append(
        Document::new()
            .with("context", args.req.context.to_document())
            .with("hook", "nestedBlockFieldValidate")
            .with("operation", args.operation)
            .with("requestOperation", args.req.operation),
    );
    if args.value.type_of() == "string" && args.value.length().to_number() > 0.0 {
        Validity::Valid
    } else {
        Validity::from("Value is required")
    }
}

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
        .field(
            rich_text("blockRichText")
                .editor(lexical().feature(blocks_feature().block(nested_field_validate_block()))),
        )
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

fn validation_items_create_access(_: AccessArgs) -> bool {
    true
}

fn validation_items_delete_access(_: AccessArgs) -> bool {
    true
}

fn validation_items_read_access(_: AccessArgs) -> bool {
    true
}

fn validation_items_update_access(_: AccessArgs) -> bool {
    true
}

fn validation_items_validate_access(args: AccessArgs) -> bool {
    args.req.operation == Some(Operation::Validate) && !is_on(&args.req, "denyValidationAccess")
}

fn title_before_change(args: FieldHookArgs) -> Option<Value> {
    args.value
}

fn title_before_validate(args: FieldHookArgs) -> Result<Option<Value>> {
    if is_on(&args.req, "throwFieldValidationError") {
        return Err(shared::invalid(
            &args.req,
            None,
            &[("title", "Collection field validation failure")],
        ));
    }
    Ok(args.value)
}

fn title_validate(args: ValidateArgs) -> Validity {
    let value = args.value.as_ref().and_then(Value::as_str);
    match value {
        Some(value) if !value.is_empty() => Validity::Valid,
        _ => "Title is required".into(),
    }
}

fn locale_sensitive_value_validate(args: ValidateArgs) -> Validity {
    let failing = args.req.context.get("failNonLocalizedFieldForLocale");
    let locale = args.req.locale.as_ref().map(Locale::as_str);
    match args.value {
        Some(value) if value != "" && !value.is_null() && failing == locale.map(Value::from) => {
            "The shared value is invalid for this locale".into()
        }
        _ => Validity::Valid,
    }
}

fn location_validate(args: ValidateArgs) -> Validity {
    match args.value {
        Some(value) if value.as_array().is_none_or(|point| point.len() != 2) => {
            "Location must use the public point tuple representation".into()
        }
        _ => Validity::Valid,
    }
}

fn after_read_value_after_read(args: FieldHookArgs) -> Option<Value> {
    let value = args.value?;
    match value.as_str() {
        Some(text) if !text.starts_with("after-read:") => Some(format!("after-read:{text}").into()),
        _ => Some(value),
    }
}

fn shared_validation_block() -> Block {
    Block::new("sharedValidationBlock").field(text("value"))
}

fn localized_validation_block() -> Block {
    Block::new("localizedValidationBlock").field(text("value").localized().required())
}

fn validation_items_before_change(args: BeforeChangeArgs) -> Result<Document> {
    if is_on(&args.req, "throwValidationHook") {
        return Err(Error::internal("collection validation hook failure"));
    }
    if is_on(&args.req, "throwValidationErrorHook") {
        return Err(shared::invalid(
            &args.req,
            None,
            &[("title", "Collection hook validation failure")],
        ));
    }
    if is_on(&args.req, "throwMultipleValidationErrors") {
        let errors = [
            ("summary", "Summary failed the first check"),
            ("summary", "Summary failed the second check"),
        ];
        return Err(shared::invalid(&args.req, None, &errors));
    }
    let mut data = args.data;
    if args.operation == Operation::Validate
        && is_on(&args.req, "replaceSharedBlockWithLocalizedBlock")
    {
        let block = json!({ "blockType": "localizedValidationBlock", "value": "" });
        data.insert("hookReplacedBlocks".into(), json!([block]));
    }
    Ok(data)
}

fn validation_items_before_validate(args: BeforeValidateArgs) -> Document {
    args.data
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

fn validation_fallback_items_update_access(args: AccessArgs) -> bool {
    if args.req.operation == Some(Operation::Validate) && is_on(&args.req, "requireValidationUser")
    {
        return args.req.user.is_some();
    }
    args.req.operation != Some(Operation::Validate)
        || args.req.api == Api::Rest
        || is_on(&args.req, "allowUpdateFallback")
}

fn update_protected_update_access(args: FieldAccessArgs) -> bool {
    is_on(&args.req, "allowFieldUpdateFallback")
}

fn update_protected_validate(args: ValidateArgs) -> Validity {
    match args.value {
        Some(value) if value != "valid" => "Update-protected field is invalid".into(),
        _ => Validity::Valid,
    }
}

fn explicitly_validated_validate(args: ValidateArgs) -> Validity {
    match args.value {
        Some(value) if value != "valid" => "Explicitly validated field is invalid".into(),
        _ => Validity::Valid,
    }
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

fn validation_where_items_update_access(args: AccessArgs) -> Access {
    if args.req.operation != Some(Operation::Validate) {
        return Access::Allow;
    }
    match args.req.context.get("validationScope") {
        Some(Value::String(scope)) => field("scope").equals(scope).into(),
        _ => Access::Deny,
    }
}

fn validation_where_items_before_validate(_: BeforeValidateArgs) {}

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

fn title_validate_access(args: FieldAccessArgs) -> bool {
    !is_on(&args.req, "denyPublishFieldValidation")
}

fn title_after_read(args: FieldHookArgs) -> Option<Value> {
    args.value
}

fn validation_publish_items_title_before_change(args: FieldHookArgs) -> Option<Value> {
    args.value
}

fn validation_publish_items_title_validate(args: ValidateArgs) -> Validity {
    let is_published = args
        .data
        .get("_status")
        .is_some_and(|status| status == "published");
    let is_rejected = args
        .value
        .as_ref()
        .is_some_and(|value| value == "reject only during update validation");
    if is_published && is_rejected && args.operation == Some(FieldOperation::Update) {
        return "The title is invalid during an update".into();
    }
    let value = args.value.as_ref().and_then(Value::as_str);
    match value {
        Some(value) if !value.is_empty() => Validity::Valid,
        _ => "Title is required".into(),
    }
}

fn nested_localized_array_before_validate(args: FieldHookArgs) -> Result<Option<Value>> {
    if is_on(&args.req, "throwStoredNestedLocalizedArrayValidationError") {
        let path = "nestedLocalizedArray.0.value";
        let error = (path, "Stored nested localized field validation failure");
        return Err(shared::invalid(&args.req, None, &[error]));
    }
    Ok(args.value)
}

fn validation_block() -> Block {
    Block::new("validationBlock").field(text("value").required())
}

fn validation_publish_items_before_validate(args: BeforeValidateArgs) -> Result<Document> {
    let title = args.data.get("title").and_then(Value::as_str);
    let is_published = args
        .data
        .get("_status")
        .is_some_and(|status| status == "published");
    match title.filter(|_| is_published) {
        Some("throw scheduled validation error") => Err(shared::invalid(
            &args.req,
            None,
            &[("title", "Scheduled validation hook rejected the title")],
        )),
        Some("throw transient scheduled error") => {
            Err(Error::internal("transient scheduled validation error"))
        }
        _ => Ok(args.data),
    }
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

fn validation_custom_buttons_items_validate_access(args: AccessArgs) -> Result<bool> {
    let data = args.data.as_deref();
    let title = data
        .and_then(|data| data.get("title"))
        .and_then(Value::as_str);
    if args.req.user.is_some()
        && args.req.method == Method::POST
        && title == Some("Reject validation request")
    {
        let label = shared::label([("en", "Request failure title")]);
        return Err(shared::invalid(
            &args.req,
            Some(label),
            &[("title", "The validation request failed.")],
        ));
    }
    Ok(args.req.user.is_some())
}

fn validation_custom_buttons_items_before_validate(args: BeforeValidateArgs) -> Result<Document> {
    let title = args.data.get("title").and_then(Value::as_str);
    if args.operation == Operation::Validate && title == Some("Return translated validation label")
    {
        let label = shared::label([("de", "Übersetzter Titel"), ("en", "Translated title")]);
        return Err(shared::invalid(
            &args.req,
            Some(label),
            &[("title", "The translated title is invalid.")],
        ));
    }
    Ok(args.data)
}

pub fn validation_denied_collection() -> Collection {
    Collection::new("validation-denied-items")
        .create_access(|_| true)
        .validate_access(|_| false)
        .field(text("title").localized())
        .versions(CollectionVersions::new().drafts(Drafts::new().validate(false)))
}

pub fn validation_non_localized_collection() -> Collection {
    Collection::new("validation-non-localized-items")
        .field(text("title"))
        .field(created_by().required())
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

fn id_validate(args: ValidateArgs) -> Validity {
    match args.value {
        Some(value) if value == "candidate-custom-id" => Validity::Valid,
        _ => "The custom ID does not match the candidate".into(),
    }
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

fn unique_value_before_change(args: FieldHookArgs) -> Option<Value> {
    let value = args.value?;
    Some(
        value
            .as_str()
            .map_or(value.clone(), |text| text.trim().into()),
    )
}
