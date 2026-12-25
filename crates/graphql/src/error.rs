use std::sync::Arc;

use cargohold_contracts::{Document, PathSegment, Value, json};

pub type Result<T, E = GraphqlError> = std::result::Result<T, E>;

#[derive(Clone, Debug)]
pub struct GraphqlError {
    pub message: String,
    pub positions: Vec<usize>,
    pub path: Option<Vec<PathSegment>>,
    pub source: Option<Arc<cargohold_contracts::Error>>,
}

impl GraphqlError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            positions: Vec::new(),
            path: None,
            source: None,
        }
    }

    pub fn at(mut self, positions: impl IntoIterator<Item = usize>) -> Self {
        self.positions = positions.into_iter().collect();
        self
    }

    pub fn located(
        mut self,
        positions: impl IntoIterator<Item = usize>,
        path: impl FnOnce() -> Vec<PathSegment>,
    ) -> Self {
        if self.path.is_none() {
            self.path = Some(path());
        }
        if self.positions.is_empty() {
            self.positions = positions.into_iter().collect();
        }
        self
    }

    pub fn locations(&self, source: &str) -> Option<Value> {
        if self.positions.is_empty() {
            return None;
        }
        let locations: Vec<Value> = self
            .positions
            .iter()
            .map(|&position| {
                let (line, column) = location(source, position);
                json!({ "line": line, "column": column })
            })
            .collect();
        Some(locations.into())
    }

    pub fn to_json(&self, source: &str) -> Value {
        let mut error = Document::new();
        error.insert("message".into(), self.message.as_str().into());
        if let Some(locations) = self.locations(source) {
            error.insert("locations".into(), locations);
        }
        if let Some(path) = &self.path {
            error.insert("path".into(), json!(path));
        }
        error.into()
    }
}

impl From<cargohold_contracts::Error> for GraphqlError {
    fn from(error: cargohold_contracts::Error) -> Self {
        let message = error.message.clone();
        Self {
            source: Some(Arc::new(error)),
            ..Self::new(message)
        }
    }
}

fn location(source: &str, position: usize) -> (usize, usize) {
    let before = source.get(..position).unwrap_or(source);
    let bytes = source.as_bytes();
    let mut line = 1;
    let mut start = 0;
    for (index, byte) in before.bytes().enumerate() {
        let is_break = match byte {
            b'\n' => true,
            b'\r' => bytes.get(index + 1) != Some(&b'\n'),
            _ => false,
        };
        if is_break {
            line += 1;
            start = index + 1;
        }
    }
    (line, before[start..].encode_utf16().count() + 1)
}
