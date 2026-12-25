use cargohold::{
    Access, AccessArgs, Collection, CollectionVersions, Config, Drafts, Error, Hierarchy, Labels,
    Localization, Result, TypescriptConfig, join, relationship, text,
};

fn versions() -> Collection {
    Collection::new("versions")
        .labels(Labels::new("Post With Versions", "Posts With Versions"))
        .field(text("title").localized())
        .field(relationship("parent", "versions").has_many(false))
        .field(join("children", ["versions"], "parent"))
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .read_access(versions_read_access)
        .hierarchy(Hierarchy::new().parent_field_name("parent"))
}

// Not ported yet: joins/hierarchy.config.ts:10
//
// ({ req }) => (req.user ? true : { _status: { equals: 'published' } })
fn versions_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("joins/hierarchy.config.ts:10"))
}

pub fn config(config: Config) -> Config {
    config
        .collection(versions())
        .localization(Localization::new(vec!["en".into(), "fr".into()], "en"))
        .typescript(TypescriptConfig::new().auto_generate(false))
}
