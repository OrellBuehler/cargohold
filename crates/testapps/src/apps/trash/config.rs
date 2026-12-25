use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::trash::collections::{
    differentiated_trash_collection, pages, posts, registrations, restricted_collection, users,
};

// Not ported yet: editor (lexicalEditor), trash/config.ts:33
pub fn config(config: Config) -> Config {
    config
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(registrations::registrations())
        .collection(restricted_collection::restricted_collection())
        .collection(differentiated_trash_collection::differentiated_trash_collection())
        .collection(users::users())
        .localization(Localization::new(vec!["en".into(), "es".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
