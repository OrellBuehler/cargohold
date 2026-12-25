use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, FieldAdmin, Position, array, collapsible,
    rich_text, text,
};

use crate::apps::lexical_mdx::mdx::hooks;

// Not ported yet: rich_text: editor (lexicalEditor), lexical-mdx/collections/Posts/index.ts:63
// Not ported yet: rich_text_unconverted: editor (lexicalEditor), lexical-mdx/collections/Posts/index.ts:86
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
        .field(rich_text("richText"))
        .field(rich_text("richTextUnconverted"))
        .versions(CollectionVersions::new().drafts(true))
}
