use cargohold::{Collection, FieldAdmin, array, group, text, upload};

pub fn with_search_fields(collection: Collection) -> Collection {
    let read_only = || FieldAdmin::new().read_only(true);
    collection
        .field(text("slug").index().admin(read_only()))
        .field(
            group("meta")
                .label("Meta")
                .index()
                .admin(read_only())
                .field(text("title").label("Title"))
                .field(text("description").label("Description"))
                .field(upload("image", "media").label("Image")),
        )
        .field(
            array("categories")
                .label("Categories")
                .admin(read_only())
                .field(text("relationTo"))
                .field(text("categoryID"))
                .field(text("title")),
        )
}
