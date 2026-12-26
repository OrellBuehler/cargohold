use cargohold_contracts::{
    Collection, CollectionAdmin, ConditionArgs, Config, DocumentExt, FieldAdmin, FieldBuilder,
    Plugin, SelectField, group, radio, relationship, select, text,
};

use crate::{
    options::options,
    translations::{add_translations, translated},
};

pub const REDIRECT_TYPES: [(&str, &str); 5] = [
    ("301", "301 - Permanent"),
    ("302", "302 - Temporary"),
    ("303", "303 - See Other"),
    ("307", "307 - Temporary Redirect"),
    ("308", "308 - Permanent Redirect"),
];

options! {
    pub struct RedirectsOptions {
        collections: Vec<String>,
        overrides: fn(Collection) -> Collection,
        redirect_type_field_override: fn(FieldBuilder<SelectField>) -> FieldBuilder<SelectField>,
        redirect_types: Vec<String>,
    }
}

pub fn redirects_plugin(options: RedirectsOptions) -> Plugin {
    Plugin::new(move |mut config: Config| {
        add_translations(&mut config, include_str!("../translations/redirects.json"));
        config.collection(redirects(&options))
    })
    .slug("@payloadcms/plugin-redirects")
}

fn is_type(kind: &'static str) -> impl Fn(ConditionArgs) -> bool {
    move |args| args.sibling_data.text("type") == Some(kind)
}

fn redirects(options: &RedirectsOptions) -> Collection {
    let mut collection = Collection::new("redirects")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().default_columns(["from", "to.type", "createdAt"]))
        .field(
            text("from")
                .index()
                .label(translated("plugin-redirects:fromUrl"))
                .required()
                .unique(),
        )
        .field(
            group("to")
                .field(
                    radio(
                        "type",
                        [
                            ("reference", translated("plugin-redirects:internalLink")),
                            ("custom", translated("plugin-redirects:customUrl")),
                        ],
                    )
                    .admin(FieldAdmin::new().layout("horizontal"))
                    .default_value("reference")
                    .label(translated("plugin-redirects:toUrlType")),
                )
                .field(
                    relationship("reference", options.collections.clone())
                        .admin(FieldAdmin::new().condition(is_type("reference")))
                        .label(translated("plugin-redirects:documentToRedirect"))
                        .required(),
                )
                .field(
                    text("url")
                        .admin(FieldAdmin::new().condition(is_type("custom")))
                        .label(translated("plugin-redirects:customUrl"))
                        .required(),
                )
                .without_label(),
        );
    if !options.redirect_types.is_empty() {
        let types = REDIRECT_TYPES
            .into_iter()
            .filter(|(value, _)| options.redirect_types.iter().any(|one| one == value));
        let field = select("type", types)
            .label(translated("plugin-redirects:redirectType"))
            .required();
        collection = collection.field(match &options.redirect_type_field_override {
            Some(change) => change.call(field),
            None => field,
        });
    }
    match &options.overrides {
        Some(change) => change.call(collection),
        None => collection,
    }
}
