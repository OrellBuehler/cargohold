use cargohold::{Collection, Config, Localization, TypescriptConfig, checkbox, text};

use crate::apps::plugin_search::collections::{pages, posts, users};

fn custom_ids_1() -> Collection {
    Collection::new("custom-ids-1")
        .field(text("id"))
        .versions(false)
}

fn custom_ids_2() -> Collection {
    Collection::new("custom-ids-2")
        .field(text("id"))
        .versions(false)
}

fn filtered_locales() -> Collection {
    Collection::new("filtered-locales")
        .field(text("title").localized())
        .field(checkbox("syncEnglishOnly"))
        .versions(false)
}

// Not ported yet: plugins (searchPlugin), plugin-search/config.ts:62
// Not ported yet: plugins (searchPlugin), plugin-search/config.ts:120
pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(pages::pages())
        .collection(posts::posts())
        .collection(custom_ids_1())
        .collection(custom_ids_2())
        .collection(filtered_locales())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
