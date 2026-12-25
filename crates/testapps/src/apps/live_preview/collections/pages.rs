use cargohold::{
    Collection, CollectionAdmin, Field, FieldAdmin, Position, UrlArgs, array, blocks, group,
    js::{Js, Prop},
    number, relationship, rich_text,
    richtext::{blocks_feature, lexical},
    tab, tabs, text, textarea, unnamed_tab, upload,
};

use crate::apps::live_preview::{
    blocks::{archive_block, call_to_action, content, media_block},
    fields::hero,
};

fn test() -> Field {
    unnamed_tab("Test")
        .field(
            number("testNumber").label("Test Number Field").admin(
                FieldAdmin::new()
                    .description("A number field for visual comparison with toolbar size inputs"),
            ),
        )
        .field(text("localizedTitle").localized())
        .field(relationship("relationToLocalized", "posts"))
        .field(
            rich_text("richTextLexical")
                .label("Rich Text — Lexical")
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(blocks_feature().block("mediaBlock").into());
                    features
                })),
        )
        .field(
            rich_text("richTextLexicalLocalized")
                .label("Rich Text — Lexical — Localized")
                .localized()
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(blocks_feature().block("mediaBlock").into());
                    features
                })),
        )
        .field(upload("relationshipAsUpload", "media"))
        .field(relationship("relationshipMonoHasOne", "posts"))
        .field(relationship("relationshipMonoHasMany", "posts").has_many(true))
        .field(relationship("relationshipPolyHasOne", ["posts"]))
        .field(relationship("relationshipPolyHasMany", ["posts"]).has_many(true))
        .field(
            array("arrayOfRelationships")
                .field(upload("uploadInArray", "media"))
                .field(rich_text("richTextInArray"))
                .field(relationship("relationshipInArrayMonoHasOne", "posts"))
                .field(relationship("relationshipInArrayMonoHasMany", "posts").has_many(true))
                .field(relationship("relationshipInArrayPolyHasOne", ["posts"]))
                .field(relationship("relationshipInArrayPolyHasMany", ["posts"]).has_many(true)),
        )
        .field(
            tabs().label("Named Tabs").tab(
                tab("tab")
                    .label("Tab")
                    .field(relationship("relationshipInTab", "posts")),
            ),
        )
        .into()
}

pub fn pages() -> Collection {
    Collection::new("pages")
        .read_access(|_| true)
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .admin(
            CollectionAdmin::new()
                .description(
                    "This collections does not use drafts or autosave. Changes are \
        sent to the iframe window in real-time to use for fully client-side \
        rendering.",
                )
                .use_as_title("title")
                .default_columns(["id", "title", "slug", "createdAt"])
                .preview(|args: UrlArgs| {
                    Some(format!(
                        "/live-preview/{}",
                        args.data.prop("slug").to_text()
                    ))
                }),
        )
        .field(
            text("slug")
                .unique()
                .required()
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(
            relationship("tenant", "tenants").admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(text("title").required())
        .field(
            tabs()
                .tab(unnamed_tab("Hero").field(hero::hero()))
                .tab(
                    unnamed_tab("Content").field(
                        blocks("layout")
                            .block(call_to_action::call_to_action())
                            .block(content::content())
                            .block(media_block::media_block())
                            .block(archive_block::archive()),
                    ),
                )
                .tab(test()),
        )
        .field(
            group("meta")
                .field(text("title"))
                .field(textarea("description"))
                .field(upload("image", "media")),
        )
        .versions(false)
}
