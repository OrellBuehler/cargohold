use cargohold::{
    Block, Collection, CollectionAdmin, array, blocks, group, number, relationship, select, tab,
    tabs, text, unnamed_tab, upload,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text"))
        .field(number("number"))
        .field(select("select", ["a", "b"]))
        .field(select("selectMany", ["a", "b"]).has_many(true))
        .field(group("group").field(text("text")).field(number("number")))
        .field(array("array").field(text("text")).field(number("number")))
        .field(blocks("blocks").block(intro()).block(cta()))
        .field(
            tabs()
                .tab(tab("tab").field(text("text")).field(number("number")))
                .tab(
                    unnamed_tab("Tab Unnamed")
                        .field(text("unnamedTabText"))
                        .field(number("unnamedTabNumber")),
                ),
        )
        .field(relationship("hasOne", "rels"))
        .field(relationship("hasMany", "rels").has_many(true))
        .field(upload("hasManyUpload", "upload").has_many(true))
        .field(relationship("hasOnePoly", ["rels"]))
        .field(relationship("hasManyPoly", ["rels"]).has_many(true))
        .versions(false)
}

fn intro() -> Block {
    Block::new("intro")
        .field(text("text"))
        .field(text("introText"))
}

fn cta() -> Block {
    Block::new("cta").field(text("text")).field(text("ctaText"))
}
