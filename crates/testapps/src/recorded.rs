use std::{
    collections::VecDeque,
    io::Read,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use cargohold::{
    Component, Config, Editor, EditorComponents, EntityConfig, Error, Field, IdType, JsonSchemas,
    Result, RichTextEditor, SanitizedConfig, SchemaPurpose, ValidateArgs, Validity, Value,
    generate_rust_types, generate_types, input_schema, json,
};
use serde::Deserialize;

use crate::describe;

#[derive(Clone, Deserialize)]
struct Call {
    definitions: Vec<(String, Value)>,
    field: String,
    schema: Value,
    types: Vec<String>,
}

#[derive(Deserialize)]
struct Input {
    config: Value,
    editors: Option<VecDeque<Call>>,
}

#[derive(Clone)]
struct RecordedEditor(Arc<Mutex<VecDeque<Call>>>);

#[async_trait]
impl RichTextEditor for RecordedEditor {
    fn name(&self) -> &str {
        "lexical"
    }

    fn components(&self) -> EditorComponents {
        EditorComponents {
            cell: Component::Disabled,
            diff: None,
            field: Component::Disabled,
        }
    }

    fn llm_instructions(&self) -> Option<Editor> {
        Some(self.clone().into())
    }

    fn json_schema(
        &self,
        schemas: &mut dyn JsonSchemas,
        field: &Field,
        _is_required: bool,
    ) -> Result<Value> {
        let call = self.0.lock().ok().and_then(|mut calls| {
            let call = calls.pop_front()?;
            calls.push_back(call.clone());
            Some(call)
        });
        let name = field.name().unwrap_or_default();
        let call = call.filter(|call| call.field == name).ok_or_else(|| {
            Error::internal(format!(
                "Payload does not ask for the schema of {name} here"
            ))
        })?;
        for (name, schema) in call.definitions {
            schemas.definitions().insert(name, schema);
        }
        for source in call.types {
            schemas.add_types(&source);
        }
        Ok(call.schema)
    }

    async fn validate(&self, _: ValidateArgs) -> Result<Validity> {
        Ok(Validity::Valid)
    }
}

fn finish(input: Input) -> Result<Value> {
    let mut config: Config = serde_json::from_value(input.config)?;
    let has_types = input.editors.is_some();
    if let Some(calls) = input.editors.filter(|calls| !calls.is_empty()) {
        config.settings.editor = Some(RecordedEditor(Arc::new(Mutex::new(calls))).into());
    }
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let (config, db) = runtime.block_on(cargohold::sanitize(config))?;
    let config = Arc::new(config);
    let types = if has_types {
        types(&config, db.default_id_type())
            .unwrap_or_else(|error| json!({ "error": error.to_string() }))
    } else {
        Value::Null
    };
    let mut answer = describe(&config, &db);
    answer["types"] = types;
    Ok(answer)
}

fn types(config: &Arc<SanitizedConfig>, id_type: IdType) -> Result<Value> {
    let text = generate_types(config, id_type)?;
    let collections = config.collections.iter().cloned();
    let globals = config.globals.iter().cloned();
    let entities = collections
        .map(EntityConfig::Collection)
        .chain(globals.map(EntityConfig::Global));
    let inputs = entities
        .map(|entity| {
            [SchemaPurpose::Discovery, SchemaPurpose::Validation]
                .into_iter()
                .map(|purpose| input_schema(config, id_type, &entity, purpose))
                .collect::<Result<Value>>()
        })
        .collect::<Result<Value>>()?;
    let rust = generate_rust_types(config, id_type)?;
    Ok(json!({ "inputs": inputs, "rust": rust, "text": text }))
}

pub fn finish_recorded() -> Result<()> {
    let mut data = String::new();
    std::io::stdin().read_to_string(&mut data)?;
    let answer = finish(serde_json::from_str(&data)?)
        .unwrap_or_else(|error| json!({ "error": error.to_string() }));
    println!("{answer}");
    Ok(())
}
