use cargohold::{
    Collection, Config, Localization, TypescriptConfig, array, group, join, relationship, text,
};

fn categories() -> Collection {
    Collection::new("categories")
        .field(text("id").required())
        .field(text("name"))
        .field(
            group("details")
                .localized()
                .field(text("label"))
                .field(join("relatedPosts", "posts", "category"))
                .field(join("arrayPosts", "posts", "array.category")),
        )
}

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .field(relationship("category", "categories"))
        .field(array("array").field(relationship("category", "categories")))
}

pub fn config(config: Config) -> Config {
    config
        .collection(categories())
        .collection(posts())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().auto_generate(false))
}
