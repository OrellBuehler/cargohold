use std::sync::Arc;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize, Serializer};

use crate::{Document, Element, SyncFunction, Value};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Language {
    #[serde(rename = "dateFNSKey")]
    pub date_fns_key: String,
    pub translations: Document,
}

#[derive(Clone, Debug)]
pub struct I18n {
    pub language: Arc<str>,
    pub fallback_language: Arc<str>,
    pub strings: Arc<Language>,
}

impl Default for I18n {
    fn default() -> Self {
        Self {
            language: "en".into(),
            fallback_language: "en".into(),
            strings: Arc::default(),
        }
    }
}

impl I18n {
    pub fn t(&self, key: &str) -> String {
        self.lookup(key, None).unwrap_or(key).into()
    }

    pub fn t_with(&self, key: &str, vars: &Document) -> String {
        let count = vars.get("count").and_then(Value::as_i64);
        replace_vars(self.lookup(key, count).unwrap_or(key), vars)
    }

    pub(crate) fn t_or(&self, key: &str, count: Option<i64>, default: &str) -> String {
        self.lookup(key, count).unwrap_or(default).into()
    }

    fn lookup(&self, key: &str, count: Option<i64>) -> Option<&str> {
        let mut group = &self.strings.translations;
        let mut segments = key.split(':').peekable();
        while let Some(segment) = segments.next() {
            if segments.peek().is_some() {
                group = group.get(segment)?.as_object()?;
                continue;
            }
            let plural = count.and_then(|count| {
                let suffixes: &[&str] = match count {
                    0 => &["zero", "other"],
                    1 => &["one", "other"],
                    2 => &["two", "other"],
                    3..=5 => &["few", "other"],
                    6.. => &["many", "other"],
                    _ => &["other"],
                };
                suffixes
                    .iter()
                    .find_map(|suffix| group.get(&format!("{segment}_{suffix}")))
            });
            return plural
                .or_else(|| group.get(segment))?
                .as_str()
                .filter(|text| !text.is_empty());
        }
        None
    }
}

fn replace_vars(text: &str, vars: &Document) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(length) = rest[start..].find("}}") else {
            break;
        };
        let end = start + length + 2;
        output.push_str(&rest[..start]);
        match vars.get(rest[start + 2..end - 2].trim()) {
            None | Some(Value::Null) => output.push_str(&rest[start..end]),
            Some(Value::String(value)) => output.push_str(value),
            Some(value) => output.push_str(&value.to_string()),
        }
        rest = &rest[end..];
    }
    output + rest
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Label {
    Text(String),
    Languages(IndexMap<String, String>),
    Function(SyncFunction<I18n, String>),
    #[serde(serialize_with = "function")]
    Element(Box<Element>),
    #[serde(serialize_with = "disabled")]
    Hidden,
}

fn function<S: Serializer>(_: &Element, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_map([("$function", true)])
}

fn disabled<S: Serializer>(serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_bool(false)
}

impl Label {
    pub fn new(function: impl Fn(I18n) -> String + Send + Sync + 'static) -> Self {
        Self::Function(SyncFunction::new(function))
    }

    pub fn languages<K: Into<String>, V: Into<String>>(
        labels: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self::Languages(
            labels
                .into_iter()
                .map(|(language, label)| (language.into(), label.into()))
                .collect(),
        )
    }

    pub fn resolve(&self, i18n: &I18n) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Languages(labels) => labels
                .get(&*i18n.language)
                .or_else(|| labels.get(&*i18n.fallback_language))
                .or_else(|| labels.values().next())
                .cloned(),
            Self::Function(function) => Some(function.call(i18n.clone())),
            Self::Element(_) | Self::Hidden => None,
        }
    }
}

impl Default for Label {
    fn default() -> Self {
        Self::Text(String::new())
    }
}

impl From<&str> for Label {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<Element> for Label {
    fn from(element: Element) -> Self {
        Self::Element(Box::new(element))
    }
}

impl From<String> for Label {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document;

    #[test]
    fn translations_follow_payload() {
        let i18n = I18n {
            strings: Arc::new(Language {
                date_fns_key: "en-US".into(),
                translations: document! {
                    "error": {
                        "invalid_one": "one is invalid",
                        "invalid_other": "{{count}} are invalid",
                        "missing": "{{label}} misses {{ other }}",
                    }
                },
            }),
            ..I18n::default()
        };
        let count = |count: i64| i18n.t_with("error:invalid", &document! { "count": count });
        assert_eq!(count(1), "one is invalid");
        assert_eq!(count(7), "7 are invalid");
        assert_eq!(
            i18n.t_with("error:missing", &document! { "label": "Title" }),
            "Title misses {{ other }}"
        );
        assert_eq!(i18n.t("error:unknown"), "error:unknown");
    }
}
