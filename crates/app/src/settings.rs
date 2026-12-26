use std::sync::Arc;

use cargohold_contracts::{Collection, Document, Language, LogLevel, Result, Settings, Value};
use indexmap::IndexMap;

use crate::{
    invalid, login_collections, system,
    timezones::{check_timezones, default_timezones},
};

const NAV_TAB: &str = "nav";

pub(crate) fn check(settings: &Settings) -> Result<()> {
    let is_token = |character: char| {
        character.is_ascii_alphanumeric() || "_!#$%&'*+.^`|~-".contains(character)
    };
    if settings.cookie_prefix.is_empty() || !settings.cookie_prefix.chars().all(is_token) {
        return Err(invalid(
            "`cookiePrefix` must contain only valid cookie-name characters; whitespace is not allowed.",
        ));
    }
    let lease = settings.jobs.processing_lease;
    if !(0..lease.duration).contains(&lease.safety_buffer) {
        return Err(invalid(
            "`jobs.processingLease.safetyBuffer` must be non-negative and less than `jobs.processingLease.duration`.",
        ));
    }
    if ![100_000, 600_000].contains(&settings.auth.password_hash_iterations) {
        return Err(invalid(
            "`auth.passwordHashIterations` must be one of 100000, 600000.",
        ));
    }
    Ok(())
}

pub(crate) fn add_defaults(
    settings: &mut Settings,
    collections: &mut Vec<Collection>,
) -> Result<()> {
    for (position, name) in [
        "Forbidden",
        "Locked",
        "MissingFile",
        "NotFound",
        "ValidationError",
    ]
    .into_iter()
    .enumerate()
    {
        if !settings.logging_levels.contains_key(name) {
            let position = position.min(settings.logging_levels.len());
            settings
                .logging_levels
                .shift_insert(position, name.into(), LogLevel::Info);
        }
    }

    if settings.admin.user.is_none() {
        if login_collections(collections).is_empty() {
            collections.push(system::default_users());
        }
        settings.admin.user = login_collections(collections).into_iter().next();
    }
    let user = settings.admin.user.as_deref().unwrap_or_default();
    if !login_collections(collections)
        .iter()
        .any(|slug| slug == user)
    {
        return Err(invalid(format!(
            "{user} is not a valid admin user collection"
        )));
    }

    let timezones = &mut settings.admin.timezones.supported_timezones;
    if timezones.is_empty() {
        *timezones = default_timezones();
    }
    check_timezones(timezones, "admin.timezones.supportedTimezones")?;

    let i18n = &mut settings.i18n;
    if i18n.supported_languages.is_empty() {
        i18n.supported_languages = [cargohold_translations::en()].into_iter().collect();
    }
    if !i18n
        .supported_languages
        .contains_key(&i18n.fallback_language)
        && let Some(first) = i18n.supported_languages.keys().next()
    {
        i18n.fallback_language = first.clone();
    }
    let mut collections = collections.iter();
    if collections.any(|collection| collection.upload.is_enabled()) {
        settings.endpoints.extend(cargohold_files::root_endpoints());
    }
    settings.endpoints.extend(cargohold_auth::root_endpoints());
    Ok(())
}

pub(crate) fn check_sidebar_tabs(settings: &Settings) -> Result<()> {
    let tabs = settings
        .admin
        .components
        .get("sidebar")
        .and_then(|sidebar| sidebar.get("tabs"));
    let Some(tabs) = tabs else {
        return Ok(());
    };
    let list = |name: &str| {
        let values = tabs.get(name).and_then(Value::as_array);
        values.into_iter().flatten()
    };
    let slugs: Vec<&str> = list("items")
        .filter_map(|tab| tab.get("slug")?.as_str())
        .collect();
    if slugs.contains(&NAV_TAB) {
        return Err(invalid(format!(
            "`admin.components.sidebar.tabs.items` cannot have a tab with the slug \"{NAV_TAB}\", because the built-in Collections tab uses it. Give the tab a different slug."
        )));
    }
    let unknown: Vec<&str> = list("order")
        .filter_map(Value::as_str)
        .filter(|slug| *slug != NAV_TAB && !slugs.contains(slug))
        .collect();
    if !unknown.is_empty() {
        return Err(invalid(format!(
            "`admin.components.sidebar.tabs.order` has slugs that match no tab: {}. Use \"{NAV_TAB}\", a slug from `tabs.items`, or \"hierarchy-<collection-slug>\" for a hierarchy collection.",
            unknown.join(", ")
        )));
    }
    Ok(())
}

pub(crate) fn finish(settings: &mut Settings, collections: &[Collection]) {
    if !settings.server_url.is_empty() {
        settings.csrf.push(settings.server_url.clone());
    }
    let adapters = &mut settings.upload.adapters;
    adapters.clear();
    for collection in collections {
        let adapter = collection.upload.get().and_then(|one| one.adapter.clone());
        if let Some(adapter) = adapter
            && !adapters.contains(&adapter)
        {
            adapters.push(adapter);
        }
    }
    let i18n = &mut settings.i18n;
    add_texts(&mut i18n.supported_languages, &i18n.translations);
}

pub(crate) fn add_translations(settings: &mut Settings, translations: &IndexMap<String, Document>) {
    let i18n = &mut settings.i18n;
    for (language, translations) in translations {
        let own = i18n.translations.entry(language.clone()).or_default();
        merge(own, translations);
    }
    add_texts(&mut i18n.supported_languages, translations);
}

fn add_texts(
    languages: &mut IndexMap<String, Arc<Language>>,
    translations: &IndexMap<String, Document>,
) {
    for (name, translations) in translations {
        if let Some(language) = languages.get_mut(name) {
            merge(&mut Arc::make_mut(language).translations, translations);
        }
    }
}

pub(crate) fn merge(own: &mut Document, more: &Document) {
    for (key, value) in more {
        match (own.get_mut(key), value) {
            (Some(Value::Object(own)), Value::Object(more)) => merge(own, more),
            _ => {
                own.insert(key.clone(), value.clone());
            }
        }
    }
}
