use cargohold::{Collection, Config, Global, Localization, TypescriptConfig, Upload, text};

use crate::apps::sdk::collections::{emails, posts, users};

fn media() -> Collection {
    Collection::new("media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}

fn text_ids() -> Collection {
    Collection::new("text-ids")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("id"))
        .field(text("shortText").max_length(5))
}

fn global() -> Global {
    Global::new("global")
        .field(text("text"))
        .field(text("shortText").max_length(5))
        .versions(true)
}

pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(posts::posts_collection())
        .collection(emails::emails_collection())
        .collection(media())
        .collection(text_ids())
        .global(global())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
