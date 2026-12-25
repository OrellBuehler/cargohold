use cargohold::{
    Collection, CollectionAdmin, ConditionArgs, Error, FieldHookArgs, FieldHookOutput, Result,
    checkbox,
};

use crate::apps::fields::collections::{
    array, blocks, checkbox, code, collapsible, conditional_logic, custom_id,
    custom_id::{custom_row_id, custom_tab_id},
    custom_id_nested, date, duplicate, email, group, indexed, json, number, point, radio,
    relationship, row, select, select_versions, slug_field, slug_field_access, slug_field_autosave,
    slug_field_localized_required, tabs, tabs2, text, textarea, ui, upload, upload_multi,
    upload_multi_poly, upload_poly, upload_restricted, upload2, uploads3,
};

pub fn collections() -> Vec<Collection> {
    vec![
        users(),
        select_versions::select_versions_fields(),
        array::array_fields(),
        blocks::block_fields(),
        checkbox::checkbox_fields(),
        code::code_fields(),
        collapsible::collapsible_fields(),
        conditional_logic::conditional_logic(),
        custom_id::custom_id(),
        custom_id_nested::custom_id_nested(),
        custom_tab_id::custom_tab_id(),
        custom_row_id::custom_row_id(),
        date::date_fields(),
        duplicate::duplicate_fields(),
        email::email_fields(),
        radio::radio_fields(),
        group::group_fields(),
        row::row_fields(),
        indexed::indexed_fields(),
        json::json_fields(),
        number::number_fields(),
        point::point_fields(),
        relationship::relationship_fields(),
        select::select_fields(),
        slug_field::slug_field(),
        slug_field_access::slug_field_access(),
        slug_field_autosave::slug_field_autosave(),
        slug_field_localized_required::slug_field_localized_required(),
        slug_field_localized_required::slug_localized_required_siblings(),
        slug_field_localized_required::slug_localized_required_nested_group(),
        slug_field_localized_required::slug_localized_required_nested_tab(),
        tabs2::tabs_fields2(),
        tabs::tabs_fields(),
        text::text_fields(),
        textarea::textarea_fields(),
        upload::uploads(),
        upload2::uploads2(),
        uploads3::uploads3(),
        upload_multi::uploads(),
        upload_poly::uploads(),
        upload_multi_poly::uploads(),
        upload_restricted::uploads(),
        ui::ui_fields(),
    ]
}

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(checkbox("canViewConditionalField").default_value(true))
}

// Not ported yet: fields/baseConfig.ts:149
//
// ({ req, value }) => {
//   req.context.configBlockVisited = true
//   return value
// }
pub fn deduplicated_text_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("fields/baseConfig.ts:149"))
}

// Not ported yet: fields/baseConfig.ts:165
//
// (data) => Boolean(data.showConditionalFields)
pub fn test_blocks_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/baseConfig.ts:217
//
// ({ req, value }) => {
//   req.context.globalBlockAfterChange = true
//   return value
// }
pub fn global_text_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("fields/baseConfig.ts:217"))
}

// Not ported yet: fields/baseConfig.ts:223
//
// ({ req, value }) => {
//   req.context.globalBlockRead = true
//   return value
// }
pub fn global_text_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("fields/baseConfig.ts:223"))
}

// Not ported yet: fields/baseConfig.ts:229
//
// ({ req, value }) => {
//   req.context.globalBlockBeforeChange = true
//   return value
// }
pub fn global_text_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("fields/baseConfig.ts:229"))
}

// Not ported yet: fields/baseConfig.ts:235
//
// ({ req, value }) => {
//   req.context.globalBlockVisited = true
//   return value
// }
pub fn global_text_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("fields/baseConfig.ts:235"))
}
