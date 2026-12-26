use cargohold::{Field, FieldAdmin, array, group, text, upload};

pub fn slug_field() -> Field {
    text("slug")
        .index()
        .admin(FieldAdmin::new().read_only(true))
        .into()
}

pub fn meta() -> Field {
    group("meta")
        .label("Meta")
        .index()
        .admin(FieldAdmin::new().read_only(true))
        .field(text("title").label("Title"))
        .field(text("description").label("Description"))
        .field(upload("image", "media").label("Image"))
        .into()
}

pub fn categories() -> Field {
    array("categories")
        .label("Categories")
        .admin(FieldAdmin::new().read_only(true))
        .field(text("relationTo"))
        .field(text("categoryID"))
        .field(text("title"))
        .into()
}
