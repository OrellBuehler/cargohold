use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, FieldAdmin, Position, array, collapsible,
    rich_text,
    richtext::{blocks_feature, fixed_toolbar_feature, lexical, table_feature, tree_view_feature},
    text,
};

use crate::apps::lexical_mdx::mdx::{
    hooks,
    jsx_blocks::{
        banner, code, inline_code, package_install_options, rest_examples, text_container,
        text_container_no_trim,
    },
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("docPath"))
        .before_change(hooks::save_mdx_before_change)
        .after_read(hooks::load_mdx_after_read)
        .field(text("docPath").required())
        .field(
            collapsible("FrontMatter")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .field(array("frontMatter").field(text("key")).field(text("value"))),
        )
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    tree_view_feature(),
                    table_feature(),
                    fixed_toolbar_feature().into(),
                    blocks_feature()
                        .block(banner::banner_block())
                        .block(code::code_block())
                        .block(package_install_options::package_install_options())
                        .block(text_container_no_trim::text_container_no_trim_block())
                        .block(text_container::text_container_block())
                        .block(rest_examples::rest_examples_block())
                        .inline_block(inline_code::inline_code_block())
                        .into(),
                ]);
                features
            })),
        )
        .field(
            rich_text("richTextUnconverted").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    tree_view_feature(),
                    table_feature(),
                    fixed_toolbar_feature().into(),
                    blocks_feature()
                        .block(banner::banner_block())
                        .block(code::code_block())
                        .block(package_install_options::package_install_options())
                        .block(text_container_no_trim::text_container_no_trim_block())
                        .block(text_container::text_container_block())
                        .block(rest_examples::rest_examples_block())
                        .inline_block(inline_code::inline_code_block())
                        .into(),
                ]);
                features
            })),
        )
        .versions(CollectionVersions::new().drafts(true))
}
