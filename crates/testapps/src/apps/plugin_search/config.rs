use cargohold::{
    AccessArgs, Collection, Config, Document, FieldAdmin, FieldHookArgs, FieldOperation,
    Localization, Position, TypescriptConfig, Value, checkbox,
    js::{Assign, Js, Prop, random_uuid},
    json,
    plugins::search::{BeforeSyncArgs, Priority, SearchOptions, SkipSyncArgs, search_plugin},
    text, textarea,
};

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

fn search_overrides(collection: Collection) -> Collection {
    collection
        .delete_access(|args: AccessArgs| args.req.user.prop("email").is("dev@payloadcms.com"))
        .field(text("id").before_change(id_before_change))
        .field(textarea("excerpt").admin(FieldAdmin::new().position(Position::Sidebar)))
        .field(text("slug").localized())
}

fn id_before_change(args: FieldHookArgs) -> Option<Value> {
    if args.operation == Some(FieldOperation::Create) {
        return Some(Value::from(random_uuid()));
    }
    None
}

fn skip_sync(args: SkipSyncArgs) -> bool {
    if args.collection_slug == "filtered-locales" && args.doc.prop("syncEnglishOnly").is_truthy() {
        return !args.locale.is("en");
    }
    false
}

fn secondary_search_overrides(mut collection: Collection) -> Collection {
    collection.slug = "secondary-search".into();
    collection.field(text("slug").localized())
}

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
        .plugin(search_plugin(
            SearchOptions::new()
                .before_sync(|args: BeforeSyncArgs| {
                    Some(
                        args.search_doc
                            .with("slug", args.original_doc.prop("slug"))
                            .with(
                                "excerpt",
                                args.original_doc
                                    .prop("excerpt")
                                    .truthy_or("This is a fallback excerpt"),
                            ),
                    )
                })
                .collections([
                    "pages",
                    "posts",
                    "custom-ids-1",
                    "custom-ids-2",
                    "filtered-locales",
                ])
                .default_priority("pages", 10)
                .default_priority(
                    "posts",
                    Priority::function(|doc: Document| {
                        if doc.prop("title").is("Hello, world!") {
                            json!(30)
                        } else {
                            json!(20)
                        }
                    }),
                )
                .search_overrides(search_overrides)
                .skip_sync(skip_sync),
        ))
        .plugin(search_plugin(
            SearchOptions::new()
                .before_sync(|args: BeforeSyncArgs| {
                    Some(
                        args.search_doc
                            .with("slug", args.original_doc.prop("slug"))
                            .with(
                                "title",
                                format!("Secondary: {}", args.original_doc.prop("title").to_text()),
                            ),
                    )
                })
                .collections(["pages", "posts"])
                .search_overrides(secondary_search_overrides),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
