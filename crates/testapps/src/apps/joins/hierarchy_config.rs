use cargohold::{
    Access, AccessArgs, Collection, CollectionVersions, Config, Drafts, Hierarchy, Labels,
    Localization, TypescriptConfig, field, join, relationship, text,
};

fn versions() -> Collection {
    Collection::new("versions")
        .labels(Labels::new("Post With Versions", "Posts With Versions"))
        .field(text("title").localized())
        .field(relationship("parent", "versions").has_many(false))
        .field(join("children", ["versions"], "parent"))
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .read_access(|args: AccessArgs| {
            if args.req.user.is_some() {
                Access::Allow
            } else {
                Access::Where(field("_status").equals("published"))
            }
        })
        .hierarchy(Hierarchy::new().parent_field_name("parent"))
}

pub fn config(config: Config) -> Config {
    config
        .collection(versions())
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
        .typescript(TypescriptConfig::new().auto_generate(false))
}
