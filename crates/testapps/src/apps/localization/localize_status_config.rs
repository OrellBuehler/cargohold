use cargohold::{Collection, CollectionVersions, Config, Localization, TypescriptConfig, text};

fn users() -> Collection {
    Collection::new("users").auth(true).versions(false)
}

fn test_migration_posts() -> Collection {
    Collection::new("testMigrationPosts")
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn test_migration_articles() -> Collection {
    Collection::new("testMigrationArticles")
        .field(text("title").localized())
        .versions(CollectionVersions::new().drafts(true))
}

fn test_no_versions() -> Collection {
    Collection::new("testNoVersions")
        .field(text("title").localized())
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .collection(test_migration_posts())
        .collection(test_migration_articles())
        .collection(test_no_versions())
        .localization(Localization::new(
            vec!["en".into(), "es".into(), "de".into()],
            "en",
        ))
        .typescript(TypescriptConfig::new().output_file("localizeStatus-payload-types.ts"))
}
