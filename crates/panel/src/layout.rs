use std::sync::LazyLock;

use cargohold_contracts::{
    Component, ComponentDataArgs, Direction, Document, Element, FilterLocalesArgs, LanguageOption,
    Layout, Node, PreferenceSource, Req, Result, SanitizedConfig, Theme, Value, json,
};

use crate::{
    client_config::ClientConfigs,
    component, component_data,
    context::{Context, cookie},
    preferences,
};

const RIGHT_TO_LEFT: [&str; 3] = ["ar", "fa", "he"];
const PLURALS: [&str; 6] = ["_zero", "_one", "_two", "_few", "_many", "_other"];

static CLIENT_TRANSLATIONS: LazyLock<Vec<&str>> =
    LazyLock::new(|| include_str!("client_translations.txt").lines().collect());

pub(crate) async fn layout(configs: &ClientConfigs, context: Context) -> Result<Layout> {
    let Context {
        req,
        user,
        permissions,
    } = context;
    let config = &req.cms.config;
    let (theme, theme_source) = theme(&req);
    let (high_contrast_mode, high_contrast_mode_source) = high_contrast(&req);
    let keys = [preferences::NAV, preferences::HELP_TOOLTIPS];
    let preferences = preferences::load(&req, &keys).await?;
    let flag = |key: &str, name: &str| preferences.get(key)?.get(name)?.as_bool();
    let mut client_config = configs.for_user(&req);
    filter_locales(&req, &mut client_config).await?;
    let mut providers = providers(config);
    let args = ComponentDataArgs {
        req: req.clone(),
        collection_slug: None,
        global_slug: None,
        id: None,
        view_type: None,
    };
    component_data::load(&args, providers.iter_mut().collect()).await?;
    let language = &*req.i18n.language;
    Ok(Layout {
        client_config,
        date_fns_key: req.i18n.strings.date_fns_key.clone(),
        dir: if RIGHT_TO_LEFT.contains(&language) {
            Direction::Rtl
        } else {
            Direction::Ltr
        },
        fallback_lang: config.i18n.fallback_language.clone(),
        high_contrast_mode,
        high_contrast_mode_source,
        is_embedded: cookie(&req, "-embed").as_deref() == Some("true"),
        is_nav_open: flag(preferences::NAV, "open").unwrap_or(true),
        language_code: language.into(),
        language_options: language_options(config),
        locale: req.locale.as_ref().map(|locale| locale.as_str().into()),
        permissions: user.is_some().then_some(permissions),
        providers,
        should_show_help_tooltips: flag(preferences::HELP_TOOLTIPS, "showHelpTooltips")
            != Some(false),
        suppress_hydration_warning: matches!(config.admin.theme, Theme::All)
            || config.admin.suppress_hydration_warning,
        theme,
        theme_source,
        translations: translations(&req),
        user,
    })
}

pub(crate) async fn filter_locales(req: &Req, client_config: &mut Value) -> Result<()> {
    let Some(localization) = &req.cms.config.localization else {
        return Ok(());
    };
    let (Some(filter), Some(client)) = (
        &localization.filter_available_locales,
        client_config.get_mut("localization"),
    ) else {
        return Ok(());
    };
    let args = FilterLocalesArgs {
        locales: localization.locales.clone(),
        req: req.clone(),
    };
    let locales = filter.call(args).await?;
    let codes: Vec<_> = locales.iter().map(|locale| &locale.code).collect();
    client["localeCodes"] = json!(codes);
    client["locales"] = json!(locales);
    Ok(())
}

pub(crate) fn language_options(config: &SanitizedConfig) -> Vec<LanguageOption> {
    let languages = config.i18n.supported_languages.iter();
    languages
        .map(|(code, language)| {
            let label = language.translations.get("general");
            let label = label.and_then(|general| general.get("thisLanguage"));
            LanguageOption {
                label: label.and_then(Value::as_str).unwrap_or(code).into(),
                value: code.clone(),
            }
        })
        .collect()
}

fn header<'a>(req: &'a Req, name: &str) -> Option<&'a str> {
    req.headers.get(name)?.to_str().ok()
}

fn theme(req: &Req) -> (String, PreferenceSource) {
    let is_known = |theme: &str| ["dark", "light"].contains(&theme);
    match req.cms.config.admin.theme {
        Theme::Dark => return ("dark".into(), PreferenceSource::Config),
        Theme::Light => return ("light".into(), PreferenceSource::Config),
        Theme::All => {}
    }
    if let Some(theme) = cookie(req, "-theme").filter(|theme| is_known(theme)) {
        return (theme, PreferenceSource::Cookies);
    }
    match header(req, "sec-ch-prefers-color-scheme").filter(|theme| is_known(theme)) {
        Some(theme) => (theme.into(), PreferenceSource::Headers),
        None => ("light".into(), PreferenceSource::Fallback),
    }
}

fn high_contrast(req: &Req) -> (bool, PreferenceSource) {
    match cookie(req, "-high-contrast-mode").as_deref() {
        Some("true") => return (true, PreferenceSource::Cookies),
        Some("false") => return (false, PreferenceSource::Cookies),
        _ => {}
    }
    match header(req, "sec-ch-prefers-contrast").map(|contrast| contrast.trim_matches('"')) {
        Some("custom" | "less" | "no-preference") => (false, PreferenceSource::Headers),
        Some("forced" | "more") => (true, PreferenceSource::Headers),
        _ => (false, PreferenceSource::Fallback),
    }
}

fn providers(config: &SanitizedConfig) -> Option<Node> {
    let providers = component::list(config.admin.components.get("providers"));
    if providers.is_empty() {
        return None;
    }
    let children: Node = Element::new("@cargohold/panel#Children").into();
    let nested = providers
        .iter()
        .rev()
        .fold(children, |children, provider: &Component| {
            let element = component::element(provider, &component::Props::new());
            element.map_or_else(
                || children.clone(),
                |element| element.prop("children", children.clone()).into(),
            )
        });
    Some(nested)
}

fn translations(req: &Req) -> Document {
    let i18n = &req.i18n;
    let own = req.cms.config.i18n.translations.get(&*i18n.language);
    let mut client = Document::new();
    for (namespace, translations) in &i18n.strings.translations {
        let Some(translations) = translations.as_object() else {
            continue;
        };
        let own = own.and_then(|own| own.get(namespace));
        let needed = translations.iter().filter(|(key, _)| {
            let base = PLURALS.iter().find_map(|plural| key.strip_suffix(plural));
            let is_client = |key: &str| {
                let is_listed = |listed: &&str| {
                    let listed = listed.split_once(':');
                    listed == Some((namespace, key))
                };
                CLIENT_TRANSLATIONS.iter().any(is_listed)
            };
            own.is_some_and(|own| own.get(*key).is_some())
                || is_client(key)
                || base.is_some_and(is_client)
        });
        let needed: Document = needed
            .map(|(key, text)| (key.clone(), text.clone()))
            .collect();
        if !needed.is_empty() {
            client.insert(namespace.clone(), needed.into());
        }
    }
    client
}
