use cargohold::{
    Block, Collection, CollectionAdmin, FieldAdmin, Position, array, blocks, checkbox, group,
    relationship, row, tab, tabs, text, upload,
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns([
                    "title",
                    "localizedText",
                    "category",
                    "updatedAt",
                    "createdAt",
                ]),
        )
        .field(text("title"))
        .field(text("localizedText").localized())
        .field(relationship("author", "users"))
        .field(
            checkbox("isFiltered").default_value(false).admin(
                FieldAdmin::new()
                    .position(Position::Sidebar)
                    .description("Hides posts for the `filtered` join field in categories"),
            ),
        )
        .field(
            text("restrictedField")
                .read_access(|_| false)
                .update_access(|_| false),
        )
        .field(text("hiddenSecret").hidden())
        .field(upload("upload", "uploads"))
        .field(relationship("category", "categories"))
        .field(relationship("categories", "categories").has_many(true))
        .field(
            relationship("categoriesLocalized", "categories")
                .has_many(true)
                .localized(),
        )
        .field(relationship("polymorphic", ["categories", "users"]))
        .field(relationship("polymorphics", ["categories", "users"]).has_many(true))
        .field(relationship("localizedPolymorphic", ["categories", "users"]).localized())
        .field(
            relationship("localizedPolymorphics", ["categories", "users"])
                .has_many(true)
                .localized(),
        )
        .field(
            group("group")
                .field(relationship("category", "categories"))
                .field(relationship("camelCaseCategory", "categories")),
        )
        .field(array("array").field(relationship("category", "categories")))
        .field(array("arrayHasMany").field(relationship("category", "categories").has_many(true)))
        .field(
            array("localizedArray")
                .localized()
                .field(relationship("category", "categories")),
        )
        .field(blocks("blocks").block(block()))
        .field(
            tabs()
                .tab(tab("first").field(text("tabText")))
                .tab(tab("tab").field(row().field(relationship("category", "categories")))),
        )
        .versions(false)
}

fn block() -> Block {
    Block::new("block").field(relationship("category", "categories"))
}
