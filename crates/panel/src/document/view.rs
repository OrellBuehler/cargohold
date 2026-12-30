use cargohold_contracts::{CollectionPermissions, Component, EntityConfig, SanitizedConfig, Value};

use crate::{
    component, document::permissions::is_permitted, entity::components, route::edit_view, url,
};

pub(crate) enum View {
    Default,
    Api,
    Versions,
    Version,
    Custom(Component, Box<View>),
    Missing,
    Unauthorized,
}

impl View {
    fn or(custom: Option<Component>, standard: Self) -> Self {
        match custom {
            Some(custom) => Self::Custom(custom, Box::new(standard)),
            None => standard,
        }
    }
}

fn custom(edit: Option<&Value>, key: &str) -> Option<Component> {
    component::parse(edit?.get(key)?.get("Component")?)
}

pub(crate) fn view(
    config: &SanitizedConfig,
    entity: &EntityConfig,
    segments: &[String],
    permissions: &CollectionPermissions,
) -> View {
    let views = components(entity).get("views");
    let edit = views.and_then(|views| views.get("edit"));
    let own = |key: &str, standard: View| View::or(custom(edit, key), standard);
    let guarded = |view: View| {
        if is_permitted(&permissions.read_versions) {
            view
        } else {
            View::Unauthorized
        }
    };
    let is_collection = matches!(entity, EntityConfig::Collection(_));
    let by_route = || {
        let base_length = if is_collection { 3 } else { 2 };
        let base = format!("/{}", segments[..base_length].join("/"));
        let route = url::admin(config, &format!("/{}", segments.join("/")));
        let found = edit_view(config, views, &base, &route)?;
        component::parse(found.config.get("Component")?)
    };
    let tail: Vec<&str> = segments.iter().skip(2).map(String::as_str).collect();
    let tail = match tail[..] {
        ["trash", _, ref rest @ ..] if is_collection => {
            return match rest {
                ["api"] => own("api", View::Api),
                ["versions"] => guarded(own("versions", View::Versions)),
                ["versions", ..] => guarded(own("version", View::Version)),
                [] | [_] => own("default", View::Default),
                _ => View::or(by_route(), View::Missing),
            };
        }
        ["create"] if is_collection => {
            return if is_permitted(&permissions.create) {
                own("default", View::Default)
            } else {
                View::Unauthorized
            };
        }
        [_, ref rest @ ..] if is_collection => rest,
        ref rest => rest,
    };
    match tail {
        [] if is_collection => match by_route() {
            None => own("default", View::Default),
            custom => View::or(custom, View::Default),
        },
        [] => own("default", View::Default),
        ["api"] => own("api", View::Api),
        ["versions"] => guarded(own("versions", View::Versions)),
        ["versions", _] => guarded(own("version", View::Version)),
        ["versions", ..] if !is_collection => guarded(own("version", View::Version)),
        [_] if !is_collection => View::or(by_route(), View::Default),
        _ => View::or(by_route(), View::Missing),
    }
}

pub(crate) fn root_override(entity: &EntityConfig) -> Option<Component> {
    let views = components(entity).get("views")?;
    custom(views.get("edit"), "root")
}
