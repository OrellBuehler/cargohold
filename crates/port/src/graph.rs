use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Result, project::SiteId};

const READER: &str = include_str!("../reader/read.mjs");

pub type NodeIndex = usize;

#[derive(Debug, Deserialize)]
pub struct Graph {
    pub configs: Vec<Loaded>,
    pub nodes: Vec<Node>,
    #[serde(skip)]
    pub references: Vec<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Loaded {
    pub entry: PathBuf,
    #[serde(default)]
    pub config: Value,
    pub error: Option<String>,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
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
    pub result: Option<Value>,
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
}

#[derive(Clone, Copy, Debug)]
pub enum Item<'g> {
    Undefined,
    Plain(&'g Value),
    Node(NodeIndex, &'g Node),
}

const MAX_DEPTH: usize = 20;

impl Graph {
    pub fn read(entries: &[PathBuf], files: BTreeMap<String, String>) -> Result<Self> {
        let folder = std::env::temp_dir().join(format!("cargohold-port-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        let reader = folder.join("read.mjs");
        let input = folder.join("input.json");
        let output = folder.join("output.json");
        fs::write(&reader, READER)?;
        fs::write(&input, serde_json::to_vec(&Input { entries, files })?)?;
        let status = Command::new("node")
            .args(["--no-deprecation", "--max-old-space-size=4096"])
            .args([&reader, &input, &output])
            .status()
            .map_err(|error| format!("Node could not be started: {error}"))?;
        let graph = fs::read(&output);
        fs::remove_dir_all(&folder)?;
        if !status.success() {
            return Err("The app's config could not be loaded, see the messages above".into());
        }
        let mut graph: Self = serde_json::from_slice(&graph?)?;
        graph.references = (0..graph.nodes.len())
            .map(|index| serde_json::json!({ "$": index }))
            .collect();
        Ok(graph)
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
