use std::{fmt, sync::Arc};

use async_trait::async_trait;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::{
    Cms, Document, Result, SanitizedConfig, Value, function::outputs, json, macros::model,
};

#[async_trait]
pub trait CommandRuntime: Send + Sync {
    fn config(&self) -> Arc<SanitizedConfig>;

    async fn cms(&self) -> Result<Cms>;
}

#[derive(Clone)]
pub struct CommandArgs {
    pub args: Document,
    pub is_json: bool,
    pub runtime: Arc<dyn CommandRuntime>,
}

impl fmt::Debug for CommandArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandArgs")
            .field("args", &self.args)
            .field("is_json", &self.is_json)
            .finish_non_exhaustive()
    }
}

impl CommandArgs {
    pub fn config(&self) -> Arc<SanitizedConfig> {
        self.runtime.config()
    }

    pub async fn cms(&self) -> Result<Cms> {
        self.runtime.cms().await
    }

    pub fn print(&self, text: impl fmt::Display) {
        if self.is_json {
            eprintln!("{text}");
        } else {
            println!("{text}");
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandOutput {
    pub exit_code: u8,
    pub result: Option<Value>,
}

impl From<Value> for CommandOutput {
    fn from(result: Value) -> Self {
        Self {
            exit_code: 0,
            result: Some(result),
        }
    }
}

outputs! {
    () => CommandOutput: |()| CommandOutput::default();
    Value => CommandOutput: |value| value.into();
    CommandOutput => CommandOutput: |value| value;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputParser {
    #[serde(rename = "parseBoolean")]
    Boolean,
    #[serde(rename = "parseDocuments")]
    Documents,
    #[serde(rename = "parseFallbackLocale")]
    FallbackLocale,
    #[serde(rename = "parseFile")]
    File,
    #[serde(rename = "parseJSON")]
    Json,
    #[serde(rename = "parseSelectedLocales")]
    SelectedLocales,
    #[serde(rename = "parseSort")]
    Sort,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct CommandInput {
        flags: Option<String>,
        #[serde(rename = "type", deserialize_with = "is_argument")]
        is_argument: bool,
        parse: Option<InputParser>,
        position: Option<u8>,
    }
}

fn is_argument<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(String::deserialize(deserializer)? == "argument")
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Command(description: String) {
        aliases: Vec<String>,
        allow_unknown_option: bool,
        examples: Vec<String>,
        #[serde(skip_deserializing)]
        handler: async fn(CommandArgs) -> CommandOutput,
        help_group: Option<String>,
        #[serde(rename = "cli")]
        inputs: IndexMap<String, CommandInput>,
        schema: Value = json!({ "type": "object", "properties": {}, "additionalProperties": false }),
    }
}

impl Command {
    pub fn optional(mut self, name: &str, schema: Value) -> Self {
        self.schema["properties"][name] = schema;
        self
    }

    pub fn required(mut self, name: &str, schema: Value) -> Self {
        match self.schema["required"].as_array_mut() {
            Some(required) => required.push(name.into()),
            None => self.schema["required"] = json!([name]),
        }
        self.optional(name, schema)
    }

    pub fn input(mut self, name: &str, input: CommandInput) -> Self {
        self.inputs.insert(name.into(), input);
        self
    }
}
