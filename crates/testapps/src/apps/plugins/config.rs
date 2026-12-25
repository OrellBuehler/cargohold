use cargohold::{
    Collection, Config, Document, Plugin, TypescriptConfig, Value, document, json, text,
};

fn users() -> Collection {
    Collection::new("users").auth(true).versions(false)
}

fn plugin(config: Config) -> Config {
    let pages = Collection::new("pages").field(text("title"));
    config.collection(pages.versions(false))
}

fn items_of(config: &Config, slug: &str) -> Vec<Value> {
    let mut plugins = config.plugins.iter();
    let plugin = plugins.find(|plugin| plugin.slug.as_deref() == Some(slug));
    let items = plugin.and_then(|plugin| plugin.options.get("items")?.as_array().cloned());
    items.unwrap_or_default()
}

fn set_items(config: &mut Config, slug: &str, items: Vec<Value>) {
    let mut plugins = config.plugins.iter_mut();
    if let Some(plugin) = plugins.find(|plugin| plugin.slug.as_deref() == Some(slug)) {
        plugin.options = document! { "items": items };
    }
}

fn reader_plugin(options: Document) -> Plugin {
    let plugin = Plugin::new(|mut config: Config| {
        let items = items_of(&config, "priority-reader").into_iter();
        let names: Value = items.map(|item| item["name"].clone()).collect();
        let custom = &mut config.settings.custom;
        let seen = custom.get("writerValue").cloned().unwrap_or_default();
        custom.insert("readerItems".into(), names);
        custom.insert("readerSawValue".into(), seen);
        config
    });
    plugin.slug("priority-reader").order(10).options(options)
}

fn optional_settings_plugin() -> Plugin {
    let plugin = Plugin::new(|mut config: Config| {
        let items = items_of(&config, "optional-settings").into();
        let custom = &mut config.settings.custom;
        custom.insert("optionalSettingsItems".into(), items);
        config
    });
    plugin.slug("optional-settings").order(10)
}

fn writer_plugin() -> Plugin {
    let plugin = Plugin::new(|mut config: Config| {
        let mut items = items_of(&config, "priority-reader");
        items.push(json!({ "name": "injected-by-writer" }));
        set_items(&mut config, "priority-reader", items);
        set_items(
            &mut config,
            "optional-settings",
            vec!["set-by-writer".into()],
        );
        let value = "written-by-low-priority".into();
        config.settings.custom.insert("writerValue".into(), value);
        config
    });
    plugin.slug("priority-writer").order(1)
}

pub fn config(config: Config) -> Config {
    config
        .collection(users())
        .plugin(Plugin::new(plugin))
        .plugin(reader_plugin(
            document! { "items": [{ "name": "user-provided" }] },
        ))
        .plugin(optional_settings_plugin())
        .plugin(writer_plugin())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
