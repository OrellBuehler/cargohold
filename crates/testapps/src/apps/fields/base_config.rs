use cargohold::{
    AdminTimezones, Collection, CollectionAdmin, ConditionArgs, FieldHookArgs, TimezoneOption,
    Value, checkbox, default_timezones,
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

pub fn deduplicated_text_before_validate(args: FieldHookArgs) -> Option<Value> {
    args.req.context.set("configBlockVisited", true);
    args.value
}

pub fn test_blocks_condition(args: ConditionArgs) -> bool {
    args.data
        .get("showConditionalFields")
        .is_some_and(|shown| shown == true)
}

pub fn global_text_after_change(args: FieldHookArgs) -> Option<Value> {
    args.req.context.set("globalBlockAfterChange", true);
    args.value
}

pub fn global_text_after_read(args: FieldHookArgs) -> Option<Value> {
    args.req.context.set("globalBlockRead", true);
    args.value
}

pub fn global_text_before_change(args: FieldHookArgs) -> Option<Value> {
    args.req.context.set("globalBlockBeforeChange", true);
    args.value
}

pub fn global_text_before_validate(args: FieldHookArgs) -> Option<Value> {
    args.req.context.set("globalBlockVisited", true);
    args.value
}

pub fn timezones() -> AdminTimezones {
    let mut supported_timezones = default_timezones();
    supported_timezones.extend([
        TimezoneOption {
            label: "(GMT-6) Monterrey, Nuevo Leon".into(),
            value: "America/Monterrey".into(),
        },
        TimezoneOption {
            label: "Custom UTC".into(),
            value: "UTC".into(),
        },
    ]);
    AdminTimezones {
        default_timezone: Some("America/Monterrey".into()),
        supported_timezones,
    }
}
