use cargohold::{
    Block, Collection, Select, array, blocks, document, group, relationship, rich_text,
    richtext::{lexical, link_feature},
    text,
};

pub fn pages() -> Collection {
    Collection::new("pages")
        .default_populate(Select(document! {
            "slug": true,
            "array": { "title": true },
            "blocks": { "some": { "title": true } },
        }))
        .read_access(|_| true)
        .field(relationship("relatedPage", "pages"))
        .field(blocks("content").block(introduction()))
        .field(text("slug").required())
        .field(text("additional"))
        .field(array("array").field(text("title")).field(text("other")))
        .field(blocks("blocks").block(some()))
        .versions(false)
}

fn introduction() -> Block {
    Block::new("introduction")
        .field(text("title").required())
        .field(
            group("link")
                .field(relationship("docPoly", ["pages"]))
                .field(relationship("doc", "pages"))
                .field(relationship("docMany", "pages").has_many(true))
                .field(relationship("docHasManyPoly", ["pages"]).has_many(true))
                .field(text("label").required()),
        )
        .field(
            rich_text("richTextLexical").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(link_feature().enabled_collections(["pages"]).into());
                features
            })),
        )
}

fn some() -> Block {
    Block::new("some").field(text("title")).field(text("other"))
}
