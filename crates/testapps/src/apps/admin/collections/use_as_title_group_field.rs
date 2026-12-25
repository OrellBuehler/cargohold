use cargohold::{Collection, CollectionAdmin, text, unnamed_group};

pub fn use_as_title_group_field() -> Collection {
    Collection::new("use-as-title-group-field")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(unnamed_group().label("unnamed group").field(text("name")))
        .versions(false)
}
