use cargohold::{
    Access, AccessArgs, Block, Document, Drafts, Error, FieldHookArgs, FieldHookOutput, Global,
    GlobalBeforeValidateArgs, GlobalVersions, JsonSchema, Result, ValidateArgs, Validity, array,
    blocks, group, json, point, rich_text, text,
};

use crate::apps::validate::shared;

fn validation_global() -> Global {
    Global::new("validation-settings")
        .read_access(validation_settings_read_access)
        .update_access(validation_settings_update_access)
        .validate_access(validation_settings_validate_access)
        .authorship(false)
        .db_name("validate")
        .field(text("title").localized().required())
        .field(text("summary").required())
        .field(text("transactionMarker"))
        .field(group("metadata").field(text("nestedTitle").required()))
        .field(point("location").validate(location_validate))
        .field(
            text("afterReadValue")
                .after_read(after_read_value_after_read)
                .validate(shared::validate_after_read_previous_value),
        )
        .before_validate(validation_settings_before_validate)
        .versions(false)
}

// Not ported yet: validate/globals.ts:30
//
// ({ req }) => {
//   recordPermissionOperation({ operation: 'read', req })
//   return true
// }
fn validation_settings_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/globals.ts:30"))
}

// Not ported yet: validate/globals.ts:34
//
// ({ req }) => {
//   recordPermissionOperation({ operation: 'update', req })
//   return true
// }
fn validation_settings_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/globals.ts:34"))
}

// Not ported yet: validate/globals.ts:38
//
// async ({ data, req }) => {
//   accessEvents.push('global')
//   const hasValidationOperation = recordPermissionOperation({ operation: 'validate', req })
//   await recordAndMutateIsolationState({ data, req, source: 'global' })
//   return hasValidationOperation && req.context.denyValidationAccess !== true
// }
fn validation_settings_validate_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/globals.ts:38"))
}

// Not ported yet: validate/globals.ts:77
//
// (value) =>
// value === undefined || (Array.isArray(value) && value.length === 2)
//   ? true
//   : 'Location must use the public point tuple representation'
fn location_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented("validate/globals.ts:77"))
}

// Not ported yet: validate/globals.ts:87
//
// ({ value }) =>
// typeof value === 'string' && !value.startsWith('after-read:')
//   ? `after-read:${value}`
//   : value
fn after_read_value_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("validate/globals.ts:87"))
}

// Not ported yet: validate/globals.ts:98
//
// ({ data, req }) => {
//   recordGraphQLValidationTransaction({ data, req, source: 'global' })
//   return data
// }
fn validation_settings_before_validate(_: GlobalBeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/globals.ts:98"))
}

fn validation_fallback_global() -> Global {
    Global::new("validation-fallback-settings")
        .update_access(validation_fallback_settings_update_access)
        .field(text("title").required())
}

// Not ported yet: validate/globals.ts:110
//
// ({ req }) => {
//   fallbackAccessEvents.push({
//     operation: req.operation,
//     source: 'global',
//   })
//
//   return req.operation !== 'validate'
//     ? true
//     : req.payloadAPI === 'REST' || req.context.allowUpdateFallback === true
// }
fn validation_fallback_settings_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/globals.ts:110"))
}

fn validation_denied_global() -> Global {
    Global::new("validation-denied-settings")
        .update_access(validation_denied_settings_update_access)
        .validate_access(|_| false)
        .field(text("title"))
        .before_validate(validation_denied_settings_before_validate)
        .versions(
            GlobalVersions::new().drafts(Drafts::new().schedule_publish(true).validate(false)),
        )
}

// Not ported yet: validate/globals.ts:133
//
// ({ req }) => req.user?.email !== 'revoked@example.com'
fn validation_denied_settings_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/globals.ts:133"))
}

// Not ported yet: validate/globals.ts:144
//
// ({ operation }) => {
//   if (operation === 'validate') {
//     scheduledValidationEvents.push(operation)
//   }
// }
fn validation_denied_settings_before_validate(
    _: GlobalBeforeValidateArgs,
) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/globals.ts:144"))
}

fn validation_write_target_global() -> Global {
    Global::new("validation-write-target-settings")
        .field(text("title").required())
        .versions(true)
}

// Not ported yet: validate/globals.ts:171
//
// ({ req }) => {
//   const validationScope = req.context.validationScope
//
//   return typeof validationScope === 'string'
//     ? {
//         scope: {
//           equals: validationScope,
//         },
//       }
//     : false
// }
fn get_validation_source_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("validate/globals.ts:171"))
}

fn validation_draft_source_global() -> Global {
    Global::new("validation-draft-source-settings")
        .validate_access(get_validation_source_access)
        .field(text("title").required())
        .field(text("scope").required())
        .before_validate(validation_draft_source_settings_before_validate)
        .versions(GlobalVersions::new().drafts(Drafts::new().validate(false)))
}

// Not ported yet: validate/globals.ts:202
//
// ({ data }) => {
//   globalValidationSourceEvents.push(validationDraftSourceGlobalSlug)
//   return data
// }
fn validation_draft_source_settings_before_validate(
    _: GlobalBeforeValidateArgs,
) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/globals.ts:202"))
}

fn validation_access_source_global() -> Global {
    Global::new("validation-access-source-settings")
        .validate_access(get_validation_source_access)
        .field(text("title").required())
        .field(text("scope").required())
        .before_validate(validation_access_source_settings_before_validate)
        .versions(GlobalVersions::new().drafts(Drafts::new().validate(false)))
}

// Not ported yet: validate/globals.ts:234
//
// ({ data }) => {
//   globalValidationSourceEvents.push(validationAccessSourceGlobalSlug)
//   return data
// }
fn validation_access_source_settings_before_validate(
    _: GlobalBeforeValidateArgs,
) -> Result<Option<Document>> {
    Err(Error::not_implemented("validate/globals.ts:234"))
}

fn publish_global() -> Global {
    Global::new("validation-publish-settings")
        .validate_access(|_| true)
        .db_name("publish_global")
        .field(text("title").localized().required())
        .field(
            array("localizedArray")
                .field(text("value").required())
                .localized()
                .min_rows(1)
                .required(),
        )
        .field(
            blocks("localizedBlocks")
                .block(global_validation_block())
                .localized()
                .min_rows(1)
                .required(),
        )
        .versions(
            GlobalVersions::new().drafts(Drafts::new().schedule_publish(true).validate(false)),
        )
}

fn global_validation_block() -> Block {
    Block::new("globalValidationBlock").field(text("value").required())
}

fn default_draft_publish_global() -> Global {
    Global::new("default-draft-publish-settings")
        .db_name("default_global")
        .field(
            blocks("layout")
                .block("default-draft-validation-block")
                .min_rows(1)
                .required(),
        )
        .versions(GlobalVersions::new().drafts(true))
}

pub fn validation_globals() -> Vec<Global> {
    vec![
        input_schema_settings(),
        validation_global(),
        validation_fallback_global(),
        validation_denied_global(),
        validation_write_target_global(),
        validation_draft_source_global(),
        validation_access_source_global(),
        publish_global(),
        default_draft_publish_global(),
    ]
}

fn input_schema_settings() -> Global {
    Global::new("input-schema-settings")
.field(array("rows")
.field(text("label")
.required()))
.field(json("metadata")
.json_schema(JsonSchema { file_match: vec!["a://settings.json".into()], schema: Some(json!({ "type": "object", "properties": { "count": { "type": "number" } } })), uri: "a://settings.json".into() }))
.field(json("coordinates")
.json_schema(JsonSchema { file_match: vec!["a://coordinates.json".into()], schema: Some(json!({
    "type": "array",
    "items": [
        { "type": "number", "maximum": 180, "minimum": -180 },
        { "type": "number", "maximum": 90, "minimum": -90 },
    ],
    "maxItems": 2,
    "minItems": 2,
})), uri: "a://coordinates.json".into() }))

.field(json("nullableCoordinates")
.json_schema(JsonSchema { file_match: vec!["a://nullable-coordinates.json".into()], schema: Some(json!({
    "anyOf": [
        {
            "type": "array",
            "items": [
                { "type": "number", "maximum": 180, "minimum": -180 },
                { "type": "number", "maximum": 90, "minimum": -90 },
            ],
            "maxItems": 2,
            "minItems": 2,
        },
        { "type": "null" },
    ],
})), uri: "a://nullable-coordinates.json".into() }))

.field(json("location")
.json_schema(JsonSchema { file_match: vec!["a://location.json".into()], schema: Some(json!({
    "anyOf": [
        {
            "type": "object",
            "properties": {
                "coords": {
                    "type": "array",
                    "items": [
                        {
                            "type": "number",
                            "maximum": 180,
                            "minimum": -180,
                        },
                        {
                            "type": "number",
                            "maximum": 90,
                            "minimum": -90,
                        },
                    ],
                    "maxItems": 2,
                    "minItems": 2,
                    "description": "Longitude and latitude",
                },
            },
        },
        { "type": "null" },
    ],
})), uri: "a://location.json".into() }))

.field(json("exclusive")
.json_schema(JsonSchema { file_match: vec!["a://exclusive.json".into()], schema: Some(json!({ "oneOf": [{ "type": ["object", "null"] }, { "type": "null" }] })), uri: "a://exclusive.json".into() }))
.field(json("settings")
.interface_name("Settings")
.json_schema(JsonSchema { file_match: vec!["a://settings.json".into()], schema: Some(json!({ "type": "object", "properties": { "count": { "type": "number" } } })), uri: "a://settings.json".into() }))
.field(json("requiredSettings")
.interface_name("Settings")
.json_schema(JsonSchema { file_match: vec!["a://settings.json".into()], schema: Some(json!({ "type": "object", "properties": { "count": { "type": "number" } } })), uri: "a://settings.json".into() })
.required())
.field(rich_text("content"))
.field(rich_text("requiredContent")
.required())
}
