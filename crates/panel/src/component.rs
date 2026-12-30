use cargohold_contracts::{Component, Element, Node, Value, json};
use indexmap::IndexMap;
use serde::Deserialize;

pub(crate) type Props = IndexMap<String, Node>;

pub(crate) const PANEL: &str = "@cargohold/panel";

const CLIENT_NAMES: [(&str, &str); 5] = [
    ("HierarchyButton", "@payloadcms/ui#HierarchyButtonClient"),
    ("HierarchyField", "@payloadcms/ui#HierarchyFieldClient"),
    (
        "HierarchyTypeFieldServer",
        "@payloadcms/ui#HierarchyTypeField",
    ),
    (
        "RscEntryLexicalField",
        "@payloadcms/richtext-lexical/client#RichTextField",
    ),
    (
        "RscEntryLexicalCell",
        "@cargohold/panel#RscEntryLexicalCell",
    ),
];

const FORWARDED: [(&str, &[&str]); 3] = [
    (
        "@payloadcms/plugin-search/client#ReindexButton",
        &["collectionLabels", "searchCollections", "searchSlug"],
    ),
    (
        "@payloadcms/ui/rsc#HierarchyButton",
        &["fieldName", "hasMany", "hierarchyCollectionSlug"],
    ),
    (
        "@payloadcms/ui/rsc#HierarchyTypeFieldServer",
        &["parentFieldName"],
    ),
];

const PANEL_NAMES: [&str; 9] = [
    "ActivityWidget",
    "CollectionCards",
    "CollectionQueryWidget",
    "DefaultNav",
    "DocumentHeader",
    "LLMInstructionsCell",
    "LexicalDiffComponent",
    "UploadDropzoneWidget",
    "WelcomeWidget",
];

pub(crate) fn panel(name: &str) -> Element {
    Element::new(format!("{PANEL}#{name}"))
}

pub(crate) fn ui(name: &str) -> Element {
    Element::new(format!("@payloadcms/ui#{name}"))
}

fn client_name(reference: String) -> String {
    let is_payload = reference.starts_with("@payloadcms/ui")
        || reference.starts_with("@payloadcms/richtext-lexical");
    let Some((package, name)) = reference.split_once('#').filter(|_| is_payload) else {
        return reference;
    };
    if let Some((_, client)) = CLIENT_NAMES.iter().find(|(server, _)| *server == name) {
        return (*client).into();
    }
    if PANEL_NAMES.contains(&name) {
        return format!("{PANEL}#{name}");
    }
    if package == "@payloadcms/ui/rsc" {
        return format!("@payloadcms/ui#{name}");
    }
    reference
}

pub(crate) fn name(component: &Component) -> Option<String> {
    component.reference().map(client_name)
}

pub(crate) fn parse(value: &Value) -> Option<Component> {
    Component::deserialize(value)
        .ok()
        .filter(|component| *component != Component::Disabled)
}

pub(crate) fn list(value: Option<&Value>) -> Vec<Component> {
    match value {
        Some(Value::Array(components)) => components.iter().filter_map(parse).collect(),
        Some(component) => parse(component).into_iter().collect(),
        None => Vec::new(),
    }
}

pub(crate) fn props<const N: usize>(entries: [(&str, Node); N]) -> Props {
    let entries = entries.into_iter();
    entries
        .filter(|(_, value)| !value.as_value().is_null())
        .map(|(key, value)| (key.into(), value))
        .collect()
}

pub(crate) fn element(component: &Component, props: &Props) -> Option<Element> {
    let mut element = Element::new(name(component)?).props(props.clone());
    if let Component::WithProps(config) = component {
        for (key, value) in config.client_props.iter().flatten() {
            element = element.prop(key, value.clone());
        }
        let forwarded = FORWARDED.iter().find(|(path, _)| *path == config.path);
        let names = forwarded.map(|(_, names)| *names).unwrap_or_default();
        for name in names {
            let value = config.server_props.as_ref().and_then(|own| own.get(*name));
            if let Some(value) = value {
                element = element.prop(name, value.clone());
            }
        }
    }
    Some(element)
}

pub(crate) fn node(component: &Component, props: &Props) -> Node {
    element(component, props).map_or_else(Node::default, Node::from)
}

pub(crate) fn node_or(component: &Component, props: &Props, standard: Node) -> Node {
    match element(component, props) {
        Some(element) if !is_empty(&standard) => element.fallback(standard).into(),
        Some(element) => element.into(),
        None => Node::default(),
    }
}

pub(crate) fn nodes(components: &[Component], props: &Props) -> Node {
    let components = components.iter().enumerate();
    components
        .filter_map(|(index, component)| {
            let mut element = element(component, props)?;
            element.key = Some(index.to_string());
            Some(element)
        })
        .collect()
}

pub(crate) fn render(value: Option<&Value>, props: &Props) -> Node {
    match value {
        Some(Value::Array(_)) => nodes(&list(value), props),
        Some(component) => parse(component).map_or_else(Node::default, |one| node(&one, props)),
        None => Node::default(),
    }
}

pub(crate) fn reference(value: Option<&Value>) -> Option<Node> {
    let component = parse(value?)?;
    Some(Node::reference(&name(&component)?))
}

pub(crate) fn is_empty(node: &Node) -> bool {
    let value = node.as_value();
    value.is_null() || *value == json!([])
}
