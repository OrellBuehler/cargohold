use serde::{Deserialize, Serialize, Serializer};

use crate::Document;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Component {
    #[default]
    Disabled,
    Path(String),
    WithProps(Box<ComponentConfig>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ComponentConfig {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_props: Option<Document>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_props: Option<Document>,
}

impl Component {
    pub fn with_props(path: impl Into<String>, client_props: Document) -> Self {
        Self::WithProps(Box::new(ComponentConfig {
            path: path.into(),
            client_props: Some(client_props),
            ..ComponentConfig::default()
        }))
    }

    pub fn reference(&self) -> Option<String> {
        let (path, export_name) = match self {
            Self::Disabled => return None,
            Self::Path(path) => (path, None),
            Self::WithProps(config) => (&config.path, config.export_name.as_deref()),
        };
        Some(match (path.split_once('#'), export_name) {
            (Some((path, _)), Some(name)) => format!("{path}#{name}"),
            (Some(_), None) => path.clone(),
            (None, name) => format!("{path}#{}", name.unwrap_or("default")),
        })
    }
}

impl From<&str> for Component {
    fn from(path: &str) -> Self {
        Self::Path(path.into())
    }
}

impl From<String> for Component {
    fn from(path: String) -> Self {
        Self::Path(path)
    }
}

impl From<ComponentConfig> for Component {
    fn from(config: ComponentConfig) -> Self {
        Self::WithProps(Box::new(config))
    }
}

impl Serialize for Component {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Disabled => serializer.serialize_bool(false),
            Self::Path(path) => serializer.serialize_str(path),
            Self::WithProps(config) => config.serialize(serializer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_name_path_and_export() {
        let reference = |component: Component| component.reference().unwrap();
        assert_eq!(reference("/a".into()), "/a#default");
        assert_eq!(reference("@x/ui/rsc#B".into()), "@x/ui/rsc#B");
        assert_eq!(
            reference(
                ComponentConfig {
                    path: "/a#B".into(),
                    export_name: Some("C".into()),
                    ..ComponentConfig::default()
                }
                .into()
            ),
            "/a#C"
        );
    }
}
