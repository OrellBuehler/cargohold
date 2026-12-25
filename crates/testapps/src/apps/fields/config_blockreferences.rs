use cargohold::{
    AdminConfig, AdminTimezones, Block, Collection, Config, FieldAdmin, Labels, Localization,
    Plugin, TypescriptConfig, blocks, document, json, text,
};

use crate::apps::{
    fields::{
        base_config,
        collections::{
            array, blocks, checkbox, code, collapsible, conditional_logic, custom_id,
            custom_id::{custom_row_id, custom_tab_id},
            custom_id_nested, date, duplicate, email, group, indexed, json, number, point, radio,
            relationship, row, select, select_versions, slug_field, slug_field_access,
            slug_field_autosave, slug_field_localized_required, tabs, tabs2, text, textarea, ui,
            upload, upload_multi, upload_multi_poly, upload_poly, upload_restricted, upload2,
            uploads3,
        },
    },
    helpers::shared::auto_dedupe_blocks_plugin,
};

fn block_fields() -> Collection {
    Collection::new("block-fields")
        .field(blocks::blocks_field())
        .field(blocks::duplicate())
        .field(blocks::collapsed_by_default_blocks())
        .field(blocks::disable_sort())
        .field(blocks::localized_blocks())
        .field(blocks::i18n_blocks())
        .field(blocks::blocks_with_localized_array())
        .field(blocks::blocks_with_similar_configs())
        .field(blocks::blocks_with_similar_group())
        .field(blocks::blocks_with_min_rows())
        .field(blocks::custom_blocks())
        .field(blocks::ui_field())
        .field(blocks::relationship_blocks())
        .field(blocks::block_with_labels())
        .field(blocks::deduplicated_blocks())
        .field(blocks::deduplicated_blocks2())
        .field(blocks::configuration())
        .field(blocks::show_conditional_fields())
        .field(blocks::conditional_group())
        .field(blocks::show_inline_blocks())
        .field(blocks::test_blocks())
        .field(blocks::localized_references_localized_block())
        .field(blocks::localized_references())
        .field(blocks::grouped_blocks())
        .field(blocks::read_only())
        .field(blocks::enabled_blocks())
        .field(blocks::blocks_with_dynamic_filter_options())
        .field(blocks::blocks_with_filter_options())
        .versions(false)
}

pub fn config_block_test() -> Block {
    Block::new("ConfigBlockTest").field(
        text("deduplicatedText").before_validate(base_config::deduplicated_text_before_validate),
    )
}

fn test_block() -> Block {
    Block::new("testBlock")
        .field(text("testField"))
        .labels(Labels::new("Test Block", "Test Blocks"))
}

pub fn conditional_reference() -> Block {
    Block::new("conditionalReference").field(
        blocks("testBlocks")
            .admin(FieldAdmin::new().condition(base_config::test_blocks_condition))
            .block(test_block())
            .default_value(json!([{ "blockType": "testBlock" }]))
            .max_rows(1)
            .min_rows(1)
            .required(),
    )
}

pub fn localized_text_reference() -> Block {
    Block::new("localizedTextReference").field(text("text").localized())
}

pub fn localized_text_reference2() -> Block {
    Block::new("localizedTextReference2").field(text("text").localized())
}

pub fn shared_block() -> Block {
    Block::new("sharedBlock").field(
        text("globalText")
            .after_change(base_config::global_text_after_change)
            .after_read(base_config::global_text_after_read)
            .before_change(base_config::global_text_before_change)
            .before_validate(base_config::global_text_before_validate),
    )
}

// Not ported yet: admin.timezones.supportedTimezones, fields/baseConfig.ts:133
pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! {
                    "afterNavLinks": ["/components/AfterNavLinks.js#AfterNavLinks"],
                    "views": {
                        "StandaloneInputs": {
                            "Component": "/components/StandaloneInputs/index.js#StandaloneInputs",
                            "path": "/standalone-inputs",
                        },
                    },
                })
                .custom(document! { "client": { "new-value": "client available" } })
                .timezones(AdminTimezones {
                    default_timezone: Some("America/Monterrey".into()),
                    ..AdminTimezones::default()
                }),
        )
        .block(config_block_test())
        .block(conditional_reference())
        .block(localized_text_reference())
        .block(localized_text_reference2())
        .block(shared_block())
        .collection(base_config::users())
        .collection(select_versions::select_versions_fields())
        .collection(array::array_fields())
        .collection(block_fields())
        .collection(checkbox::checkbox_fields())
        .collection(code::code_fields())
        .collection(collapsible::collapsible_fields())
        .collection(conditional_logic::conditional_logic())
        .collection(custom_id::custom_id())
        .collection(custom_id_nested::custom_id_nested())
        .collection(custom_tab_id::custom_tab_id())
        .collection(custom_row_id::custom_row_id())
        .collection(date::date_fields())
        .collection(duplicate::duplicate_fields())
        .collection(email::email_fields())
        .collection(radio::radio_fields())
        .collection(group::group_fields())
        .collection(row::row_fields())
        .collection(indexed::indexed_fields())
        .collection(json::json_fields())
        .collection(number::number_fields())
        .collection(point::point_fields())
        .collection(relationship::relationship_fields())
        .collection(select::select_fields())
        .collection(slug_field::slug_field())
        .collection(slug_field_access::slug_field_access())
        .collection(slug_field_autosave::slug_field_autosave())
        .collection(slug_field_localized_required::slug_field_localized_required())
        .collection(slug_field_localized_required::slug_localized_required_siblings())
        .collection(slug_field_localized_required::slug_localized_required_nested_group())
        .collection(slug_field_localized_required::slug_localized_required_nested_tab())
        .collection(tabs2::tabs_fields2())
        .collection(tabs::tabs_fields())
        .collection(text::text_fields())
        .collection(textarea::textarea_fields())
        .collection(upload::uploads())
        .collection(upload2::uploads2())
        .collection(uploads3::uploads3())
        .collection(upload_multi::uploads())
        .collection(upload_poly::uploads())
        .collection(upload_multi_poly::uploads())
        .collection(upload_restricted::uploads())
        .collection(ui::ui_fields())
        .custom(document! {
            "client": { "new-value": "client available" },
            "server": { "new-server-value": "only available on server" },
        })
        .localization(Localization::new(vec!["en".into(), "es".into()], "en").fallback(true))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .plugin(Plugin::new(auto_dedupe_blocks_plugin::plugin))
}
