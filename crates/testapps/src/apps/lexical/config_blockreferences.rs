use cargohold::{
    AdminConfig, Collection, CollectionAdmin, Component, Config, Field, FieldAdmin,
    FieldComponents, I18nOptions, Localization, Plugin, TypescriptConfig, document, languages,
    rich_text,
    richtext::{
        blocks_feature, fixed_toolbar_feature, heading_feature, lexical, lexical_admin,
        link_feature, table_feature, tree_view_feature, upload_feature,
    },
    select, text, textarea, ui,
};

use crate::apps::{
    helpers::shared::auto_dedupe_blocks_plugin,
    lexical::{
        collections::{
            array, lexical, lexical::blocks, lexical_access_control, lexical_autosave,
            lexical_autosave_block, lexical_benchmark, lexical_copy_paste, lexical_custom_cell,
            lexical_fully_featured, lexical_heading_feature, lexical_in_block,
            lexical_jsx_converter, lexical_link_feature, lexical_lists_feature, lexical_localized,
            lexical_nested_blocks, lexical_object_reference_bug, lexical_relationships,
            lexical_slug_field_name_collision, lexical_views, lexical_views_frontend,
            lexical_views_nested, lexical_views_provider, lexical_views_provider_default,
            lexical_views_provider_fallback, on_demand_form, on_demand_outside_form, rich_text,
            text, upload,
        },
        globals::tabs_with_rich_text,
    },
};

fn lexical_fields_fields() -> Vec<Field> {
    vec![rich_text("caption").editor(lexical()).into()]
}

// Not ported yet: lexical_with_blocks: editor.features, lexical/collections/Lexical/index.ts:389
fn lexical_fields() -> Collection {
    Collection::new("lexical-fields")
        .read_access(|_| true)
        .admin(
            CollectionAdmin::new()
                .list_searchable_fields(["title", "richTextLexicalCustomFields"])
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(rich_text("lexicalRootEditor"))
        .field(
            rich_text("lexicalSimple")
                .admin(FieldAdmin::new().description("A simple lexical field"))
                .editor(
                    lexical()
                        .feature(tree_view_feature())
                        .feature(
                            blocks_feature()
                                .block(blocks::rich_text_block())
                                .block(blocks::text_block())
                                .block(blocks::upload_and_rich_text_block())
                                .block(blocks::select_field_block())
                                .block(blocks::relationship_block())
                                .block(blocks::relationship_has_many_block())
                                .block(blocks::sub_block_block())
                                .block(blocks::radio_buttons_block())
                                .block(blocks::conditional_layout_block()),
                        )
                        .feature(heading_feature().enabled_heading_sizes(["h2", "h4"])),
                ),
        )
        .field(
            ui("clearLexicalState").admin(FieldAdmin::new().components(FieldComponents {
                field: Some(Component::with_props(
                    "/collections/Lexical/components/ClearState.js#ClearState",
                    document! { "fieldName": "lexicalSimple" },
                )),
                ..FieldComponents::default()
            })),
        )
        .field(
            rich_text("lexicalWithBlocks")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            description: Some("/collections/Lexical/components/Description.js#Description".into()),
                            ..FieldComponents::default()
                        })
                        .description("Should not be rendered"),
                )
                .editor(
                    lexical()
                        .features_with(|args| {
                            let mut features = args.default_features;
                            features.extend([
                                tree_view_feature(),
                                fixed_toolbar_feature().into(),
                                link_feature()
                                    .fields(|args| {
                                        let mut fields = args.default_fields;
                                        fields.push(
                                            select("rel", ["noopener", "noreferrer", "nofollow"])
                                                .admin(FieldAdmin::new().description(
                                                    "The rel attribute defines the relationship between a linked resource \
        and the current document. This is a custom link field.",
                                                ))
                                                .has_many(true)
                                                .label("Rel Attribute")
                                                .into(),
                                        );
                                        fields
                                    })
                                    .into(),
                                upload_feature()
                                    .collection("uploads", lexical_fields_fields())
                                    .into(),
                                blocks_feature()
                                    .block("validationBlock")
                                    .block("filterOptionsBlock")
                                    .block("asyncHooksBlock")
                                    .block("richTextBlock")
                                    .block("textRequired")
                                    .block("uploadAndRichText")
                                    .block("select")
                                    .block("relationshipBlock")
                                    .block("relationshipHasManyBlock")
                                    .block("subBlockLexical")
                                    .block("radioButtons")
                                    .block("conditionalLayout")
                                    .block("tabBlock")
                                    .block("code")
                                    .block("noBlockName")
                                    .block("myBlock")
                                    .block("myBlockWithLabel")
                                    .block("myBlockWithBlock")
                                    .block("BlockRSC")
                                    .block("myBlockWithBlockAndLabel")
                                    .inline_block("AvatarGroup")
                                    .inline_block("myInlineBlock")
                                    .inline_block("myInlineBlockWithLabel")
                                    .inline_block("myInlineBlockWithBlock")
                                    .inline_block("myInlineBlockWithBlockAndLabel")
                                    .into(),
                                table_feature(),
                            ]);
                            features
                        })
                        .admin(lexical_admin().hide_gutter(false)),
                )
                .required(),
        )
        .field(textarea("lexicalWithBlocks_markdown").after_read(lexical::lexical_with_blocks_markdown_after_read))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .block(lexical_nested_blocks::nested_block())
        .block(lexical_nested_blocks::block_with_block_ref())
        .block(blocks::validation_block())
        .block(blocks::filter_options_block())
        .block(blocks::async_hooks_block())
        .block(blocks::rich_text_block())
        .block(blocks::text_block())
        .block(blocks::upload_and_rich_text_block())
        .block(blocks::select_field_block())
        .block(blocks::relationship_block())
        .block(blocks::relationship_has_many_block())
        .block(blocks::sub_block_block())
        .block(blocks::radio_buttons_block())
        .block(blocks::conditional_layout_block())
        .block(blocks::tab_block())
        .block(blocks::code_block())
        .block(blocks::no_block_name_block())
        .block(lexical::my_block())
        .block(lexical::my_block_with_label())
        .block(lexical::my_block_with_block())
        .block(lexical::block_rsc())
        .block(lexical::my_block_with_block_and_label())
        .block(lexical::avatar_group())
        .block(lexical::my_inline_block())
        .block(lexical::my_inline_block_with_label())
        .block(lexical::my_inline_block_with_block())
        .block(lexical::my_inline_block_with_block_and_label())
        .collection(lexical_benchmark::lexical_benchmark())
        .collection(lexical_fully_featured::lexical_fully_featured())
        .collection(lexical_autosave::lexical_autosave())
        .collection(lexical_link_feature::lexical_link_feature())
        .collection(lexical_link_feature::lexical_link_feature_autosave())
        .collection(lexical_lists_feature::lexical_lists_feature())
        .collection(lexical_heading_feature::lexical_heading_feature())
        .collection(lexical_jsx_converter::lexical_jsx_converter())
        .collection(lexical_fields())
        .collection(lexical_views::lexical_views())
        .collection(lexical_views_frontend::lexical_views_frontend())
        .collection(lexical_views_provider::lexical_views_provider())
        .collection(lexical_views_provider_default::lexical_views_provider_default())
        .collection(lexical_views_provider_fallback::lexical_views_provider_fallback())
        .collection(lexical_views_nested::lexical_views_nested())
        .collection(lexical_localized::lexical_localized_fields())
        .collection(lexical_object_reference_bug::lexical_object_reference_bug_collection())
        .collection(lexical_in_block::lexical_in_block())
        .collection(lexical_autosave_block::lexical_autosave_block())
        .collection(lexical_access_control::lexical_access_control())
        .collection(lexical_relationships::lexical_relationships_fields())
        .collection(lexical_slug_field_name_collision::lexical_slug_field_name_collision())
        .collection(lexical_nested_blocks::lexical_nested_blocks())
        .collection(lexical_copy_paste::lexical_copy_paste())
        .collection(rich_text::rich_text_fields())
        .collection(text::text_fields())
        .collection(upload::uploads())
        .collection(upload::uploads2())
        .collection(array::array_fields())
        .collection(on_demand_form::on_demand_form())
        .collection(on_demand_outside_form::on_demand_outside_form())
        .collection(lexical_custom_cell::lexical_custom_cell())
        .global(tabs_with_rich_text::tabs_with_rich_text())
        .admin(AdminConfig::new().components(document! {
            "beforeDashboard": [
                {
                    "path": "./components/CollectionsExplained.js#CollectionsExplained",
                },
            ],
            "views": {
                "custom": {
                    "Component": "./components/Image.js#Image",
                    "path": "/custom-image",
                },
            },
        }))
        .i18n(I18nOptions {
            supported_languages: [languages::en(), languages::es(), languages::he()].into(),
            ..I18nOptions::default()
        })
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "he".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
        .plugin(Plugin::new(auto_dedupe_blocks_plugin::plugin))
}
