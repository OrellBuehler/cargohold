use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::Value;

use crate::{Document, Result, SyncFunction, macros::model};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JsPattern {
    pub source: String,
    pub flags: String,
}

impl JsPattern {
    pub fn new(source: impl Into<String>, flags: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            flags: flags.into(),
        }
    }
}

impl From<&str> for JsPattern {
    fn from(source: &str) -> Self {
        Self::new(source, "")
    }
}

impl Serialize for JsPattern {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Self { source, flags } = self;
        serializer.collect_map([("$regexp", format!("/{source}/{flags}"))])
    }
}

impl<'de> Deserialize<'de> for JsPattern {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Written {
            #[serde(rename = "$regexp")]
            regexp: String,
        }

        let written = Written::deserialize(deserializer)?.regexp;
        let parts = written
            .strip_prefix('/')
            .and_then(|rest| rest.rsplit_once('/'));
        let (source, flags) = parts.ok_or_else(|| D::Error::custom("not a pattern"))?;
        Ok(Self::new(source, flags))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsxEnd {
    Pattern(JsPattern),
    #[serde(rename_all = "camelCase")]
    Config {
        #[serde(default)]
        optional: bool,
        reg_exp: JsPattern,
    },
}

impl JsxEnd {
    pub fn optional(pattern: impl Into<JsPattern>) -> Self {
        Self::Config {
            optional: true,
            reg_exp: pattern.into(),
        }
    }

    pub fn pattern(&self) -> &JsPattern {
        match self {
            Self::Pattern(pattern) => pattern,
            Self::Config { reg_exp, .. } => reg_exp,
        }
    }

    pub fn is_optional(&self) -> bool {
        matches!(self, Self::Config { optional: true, .. })
    }
}

impl<P: Into<JsPattern>> From<P> for JsxEnd {
    fn from(pattern: P) -> Self {
        Self::Pattern(pattern.into())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsxMatch {
    pub groups: Vec<Option<String>>,
    pub input: String,
}

#[derive(Clone, Debug)]
pub struct JsxImportArgs {
    pub children: String,
    pub close_match: Option<JsxMatch>,
    pub markdown_to_lexical: SyncFunction<String, Result<Value>>,
    pub open_match: JsxMatch,
    pub props: Document,
}

#[derive(Clone, Debug)]
pub struct JsxExportArgs {
    pub fields: Document,
    pub lexical_to_markdown: SyncFunction<Value, Result<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JsxExport {
    Tag {
        children: Option<String>,
        props: Document,
    },
    Text(String),
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct BlockJsx {
        custom_end_regex: Option<JsxEnd>,
        custom_start_regex: Option<JsPattern>,
        do_not_trim_children: bool,
        export: fn(JsxExportArgs) -> Result<Option<JsxExport>>,
        import: fn(JsxImportArgs) -> Result<Option<Document>>,
    }
}
