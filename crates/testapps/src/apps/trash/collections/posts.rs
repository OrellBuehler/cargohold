use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, rich_text, tabs, text, unnamed_tab,
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(true)
        .field(text("title").required())
        .field(text("localizedField").localized())
        .field(rich_text("richText"))
        .field(tabs().tab(unnamed_tab("Tab").field(rich_text("richTextInTab"))))
        .versions(CollectionVersions::new().drafts(true))
}
