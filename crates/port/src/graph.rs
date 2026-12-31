use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use oxc::semantic::SymbolId;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::{
    Result,
    project::{FileId, SiteId},
};

const READER: &str = include_str!("../reader/read.mjs");

pub type NodeIndex = usize;

#[derive(Debug, Deserialize)]
pub struct Graph {
    #[serde(default, deserialize_with = "by_site")]
    pub choices: HashMap<SiteId, Choice>,
    pub configs: Vec<Loaded>,
    #[serde(default)]
    pub decisions: BTreeSet<SiteId>,
    #[serde(default)]
    pub environment: Vec<(String, String)>,
    pub nodes: Vec<Node>,
    pub used: usize,
    #[serde(default)]
    pub files: Vec<(FileId, Vec<(String, Value)>)>,
    #[serde(default)]
    pub schemas: Vec<(SiteId, Value)>,
    #[serde(skip)]
    pub captured: HashMap<NodeIndex, Vec<SymbolId>>,
    #[serde(skip)]
    pub literals: HashMap<SiteId, Value>,
    #[serde(skip)]
    pub references: Vec<Value>,
    #[serde(skip)]
    pub root: PathBuf,
    #[serde(default)]
    pub variables: BTreeSet<String>,
    #[serde(skip)]
    pub written: Vec<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Trace<'g> {
    pub is_written: bool,
    pub variable: &'g str,
}

#[derive(Debug, Deserialize)]
pub struct Choice {
    pub is: bool,
    pub site: SiteId,
    pub yes: Value,
    pub no: Value,
}

fn by_site<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<HashMap<SiteId, Choice>, D::Error> {
    let choices = Vec::<Choice>::deserialize(deserializer)?.into_iter();
    Ok(choices.map(|choice| (choice.site, choice)).collect())
}

#[derive(Debug, Deserialize)]
pub struct Loaded {
    pub entry: PathBuf,
    #[serde(default)]
    pub config: Value,
    pub error: Option<String>,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
    #[serde(default)]
    pub timers: Vec<Timer>,
}

#[derive(Debug, Deserialize)]
pub struct Timer {
    pub delay: f64,
    pub work: Value,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Plugin {
    pub name: String,
    #[serde(default)]
    pub after: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Node {
    #[serde(flatten)]
    pub kind: NodeKind,
    pub site: Option<SiteId>,
    pub call: Option<Call>,
    pub changes: Option<Value>,
    pub place: Option<(usize, usize)>,
    pub result: Option<Value>,
    pub schema: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Call {
    pub site: SiteId,
    pub args: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum NodeKind {
    Array {
        items: Vec<Value>,
    },
    Function {
        name: String,
        source: Option<String>,
        environment: Vec<(String, Value)>,
        properties: Vec<(String, Value)>,
    },
    Object {
        properties: Vec<(String, Value)>,
    },
    Other {
        name: String,
        text: String,
        items: Option<Value>,
    },
}

#[derive(Serialize)]
struct Input<'a> {
    entries: &'a [PathBuf],
    files: BTreeMap<String, String>,
    root: &'a Path,
}

#[derive(Clone, Copy, Debug)]
pub enum Item<'g> {
    Undefined,
    Plain(&'g Value),
    Node(NodeIndex, &'g Node),
}

const MAX_COMMON: usize = 5;
const MAX_DEPTH: usize = 20;

impl Graph {
    pub fn holds_environment(&self, value: &Value) -> bool {
        match value {
            Value::Array(items) => items.iter().any(|item| self.holds_environment(item)),
            Value::Object(object) => object.values().any(|item| self.holds_environment(item)),
            Value::String(text) => self.environment.iter().enumerate().any(|(at, (_, own))| {
                if own.len() <= MAX_COMMON || !text.contains(own) {
                    return false;
                }
                if Path::new(own).starts_with(&self.root) && **own != *self.root {
                    return self.keeps(at, text);
                }
                let inner = Path::new(text).strip_prefix(&self.root).ok();
                let inner = inner.map_or(text.as_str().into(), Path::to_string_lossy);
                self.keeps(at, &inner)
            }),
            _ => false,
        }
    }

    pub fn trace(&self, value: &Value, is_known: &impl Fn(&str) -> bool) -> Option<Trace<'_>> {
        let own = |text: &str| {
            let variables = self.environment.iter().enumerate();
            let known = variables.filter(|(at, (name, own))| {
                own.len() > MAX_COMMON && is_known(name) && self.keeps(*at, text)
            });
            let traces = known.map(|(at, (name, own))| Trace {
                is_written: self.written[at].contains(own),
                variable: name,
            });
            traces.min()
        };
        match value {
            Value::Array(items) => {
                let traces = items.iter().filter_map(|item| self.trace(item, is_known));
                traces.min()
            }
            Value::Object(object) => {
                let keys = object.keys().filter_map(|key| own(key));
                let values = object
                    .values()
                    .filter_map(|item| self.trace(item, is_known));
                keys.chain(values).min()
            }
            Value::String(text) => own(text),
            _ => None,
        }
    }

    fn keeps(&self, at: usize, text: &str) -> bool {
        let (_, own) = &self.environment[at];
        let longer = self.written[at].iter().filter(|text| *text != own);
        text.contains(own)
            && longer
                .fold(text.to_string(), |text, longer| text.replace(longer, "\0"))
                .contains(own)
    }

    pub fn find_written(&mut self, texts: &BTreeSet<String>) {
        let written = self.environment.iter().map(|(_, own)| {
            let is_common = own.len() <= MAX_COMMON;
            let holding = texts.iter().filter(|text| !is_common && text.contains(own));
            let mut holding: Vec<String> = holding.cloned().collect();
            holding.sort_by_key(|text| Reverse(text.len()));
            holding
        });
        self.written = written.collect();
    }

    pub fn read(
        root: &Path,
        entries: &[PathBuf],
        files: BTreeMap<String, String>,
        start: &Path,
    ) -> Result<Self> {
        let folder = std::env::temp_dir().join(format!("cargohold-port-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        let reader = folder.join("read.mjs");
        let input = folder.join("input.json");
        let output = folder.join("output.json");
        fs::write(&reader, READER)?;
        fs::write(
            &input,
            serde_json::to_vec(&Input {
                entries,
                files,
                root,
            })?,
        )?;
        let status = Command::new("node")
            .args(["--no-deprecation", "--max-old-space-size=4096"])
            .args([&reader, &input, &output])
            .current_dir(start)
            .status()
            .map_err(|error| format!("Node could not be started: {error}"))?;
        let graph = fs::read(&output);
        fs::remove_dir_all(&folder)?;
        if !status.success() {
            return Err("The app's config could not be loaded, see the messages above".into());
        }
        let mut graph: Self = serde_json::from_slice(&graph?)?;
        graph.root = root.to_path_buf();
        graph.references = (0..graph.nodes.len())
            .map(|index| serde_json::json!({ "$": index }))
            .collect();
        Ok(graph)
    }

    pub fn known<'g>(&'g self, file: FileId, name: &str) -> Option<&'g Value> {
        let (_, known) = self.files.iter().find(|(id, _)| *id == file)?;
        let (_, value) = known.iter().find(|(own, _)| own == name)?;
        Some(value)
    }

    pub fn item<'g>(&'g self, value: &'g Value) -> Item<'g> {
        let Value::Object(object) = value else {
            return Item::Plain(value);
        };
        match object.get("$").and_then(Value::as_u64) {
            Some(index) => Item::Node(index as usize, &self.nodes[index as usize]),
            None if object.contains_key("$undefined") => Item::Undefined,
            None => Item::Plain(value),
        }
    }

    pub fn object<'g>(&'g self, value: &'g Value) -> Option<&'g [(String, Value)]> {
        match self.item(value) {
            Item::Node(
                _,
                Node {
                    kind: NodeKind::Object { properties },
                    ..
                },
            ) => Some(properties),
            _ => None,
        }
    }

    pub fn array<'g>(&'g self, value: &'g Value) -> Option<&'g [Value]> {
        match self.item(value) {
            Item::Node(
                _,
                Node {
                    kind: NodeKind::Array { items },
                    ..
                },
            ) => Some(items),
            _ => None,
        }
    }

    pub fn is_function(&self, value: &Value) -> bool {
        matches!(
            self.item(value),
            Item::Node(
                _,
                Node {
                    kind: NodeKind::Function { .. },
                    ..
                }
            )
        )
    }

    pub fn get<'g>(&'g self, value: &'g Value, key: &str) -> Option<&'g Value> {
        self.object(value)?
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn member<'g>(&'g self, value: &'g Value, key: &str) -> Option<&'g Value> {
        let properties = match self.item(value) {
            Item::Node(_, node) => match &node.kind {
                NodeKind::Function { properties, .. } | NodeKind::Object { properties } => {
                    properties
                }
                _ => return None,
            },
            _ => return None,
        };
        let mut found = properties.iter().filter(|(name, _)| name == key);
        found.next().map(|(_, value)| value)
    }

    pub fn text<'g>(&'g self, value: &'g Value, key: &str) -> Option<&'g str> {
        self.get(value, key)?.as_str()
    }

    pub fn plain(&self, value: &Value, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        match self.item(value) {
            Item::Plain(Value::Object(_) | Value::Array(_)) | Item::Undefined => None,
            Item::Plain(value) => Some(value.clone()),
            Item::Node(_, node) if node.schema.is_some() => None,
            Item::Node(_, node) => match &node.kind {
                NodeKind::Array { items } => items
                    .iter()
                    .map(|item| self.plain(item, depth + 1))
                    .collect(),
                NodeKind::Object { properties } => {
                    let parts = properties
                        .iter()
                        .map(|(key, value)| Some((key.clone(), self.plain(value, depth + 1)?)));
                    parts.collect::<Option<Map<_, _>>>().map(Value::from)
                }
                _ => None,
            },
        }
    }

    pub fn collection<'g>(&'g self, value: &'g Value) -> Option<(&'g str, Value)> {
        match self.item(value) {
            Item::Node(
                _,
                Node {
                    kind: NodeKind::Other { name, items, .. },
                    ..
                },
            ) => Some((name, self.plain(items.as_ref()?, 0)?)),
            _ => None,
        }
    }

    pub fn json(&self, value: &Value) -> Value {
        match self.item(value) {
            Item::Undefined => Value::Null,
            Item::Plain(value) => value.clone(),
            Item::Node(_, node) => match &node.kind {
                NodeKind::Array { items } => items.iter().map(|item| self.json(item)).collect(),
                NodeKind::Object { properties } => properties
                    .iter()
                    .map(|(key, value)| (key.clone(), self.json(value)))
                    .collect::<Map<_, _>>()
                    .into(),
                NodeKind::Function { .. } => serde_json::json!({ "$function": true }),
                NodeKind::Other { text, .. } => text.clone().into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn texts_of_the_app_do_not_count_as_values_of_variables() {
        let known = json!({
            "configs": [],
            "environment": [["SHOP_NAME", "Corner shop"], ["TOKEN", "token-1234"], ["USER", "shop"]],
            "nodes": [],
            "used": 0,
        });
        let mut graph: Graph = serde_json::from_value(known).unwrap();
        let texts = ["Corner shop", "Seen by the Corner shop.", "shop"];
        graph.find_written(&texts.map(str::to_string).into());
        let trace = |value: Value| {
            let found = graph.trace(&value, &|_| true);
            found.map(|trace| (trace.variable, trace.is_written))
        };
        let same = Some(("SHOP_NAME", true));
        let secret = Some(("TOKEN", false));
        assert_eq!(trace(json!("Seen by the Corner shop.")), None);
        assert_eq!(
            trace(json!(["the shop", "Seen by the Corner shop. Not here."])),
            None
        );
        assert_eq!(trace(json!("News of the Corner shop")), same);
        assert_eq!(trace(json!("Corner shop: Seen by the Corner shop.")), same);
        assert_eq!(
            trace(json!({ "key": ["Corner shop", "is token-1234"] })),
            secret
        );
        assert_eq!(trace(json!({ "token-1234": 1 })), secret);
        assert!(!graph.holds_environment(&json!(["Seen by the Corner shop."])));
        assert!(graph.holds_environment(&json!("Corner shop")));
    }
}
