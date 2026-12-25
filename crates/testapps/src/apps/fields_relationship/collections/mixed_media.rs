use cargohold::{Collection, relationship};

pub fn mixed_media() -> Collection {
    Collection::new("mixed-media")
        .field(relationship("relatedMedia", ["videos", "podcasts"]).has_many(true))
        .versions(false)
}
