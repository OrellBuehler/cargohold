use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use cargohold_contracts::{
    Auth, Block, DateField, Document, EntityConfig, Error, Field, FieldKind, FlattenedBlock,
    FlattenedField, IdType, JsonSchemaArgs, JsonSchemas, Label, LoginWithUsername, Relation,
    Result, SanitizedCollection, SanitizedConfig, SchemaPurpose, SchemaVariant, SelectOption,
    TimezoneOption, Toggle, Value, Widget, WidgetWidth, flatten_fields, json, text, to_json,
};
use sha2::{Digest, Sha256};

use crate::{
    inflect::{is_plural, singular},
    invalid, to_words,
};

const WIDTHS: [WidgetWidth; 6] = [
    WidgetWidth::XSmall,
    WidgetWidth::Small,
    WidgetWidth::Medium,
    WidgetWidth::Large,
    WidgetWidth::XLarge,
    WidgetWidth::Full,
];

pub(super) struct Schemas<'a> {
    config: &'a SanitizedConfig,
    id_type: IdType,
    language: &'a str,
    id_types: HashMap<String, &'static str>,
    inlines_blocks: bool,
    variant: SchemaVariant,
    purpose: Option<SchemaPurpose>,
    definitions: Document,
    explicit_names: HashSet<String>,
    select_names: HashSet<String>,
    pub types: Vec<String>,
}

fn reference(name: &str) -> Value {
    json!({ "$ref": format!("#/$defs/{name}") })
}

fn joined_words(slug: &str) -> String {
    to_words(slug).split_whitespace().collect()
}

fn singular_name(slug: &str) -> String {
    let words = joined_words(slug);
    if is_plural(slug) {
        singular(&words)
    } else {
        words
    }
}

fn capitalized(slug: &str) -> String {
    let mut chars = slug.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn has_condition(field: &Field) -> bool {
    field.base.admin.condition.is_some()
}

fn is_required(field: &FlattenedField) -> bool {
    if has_condition(field) {
        return false;
    }
    if field.affects_data() && field.required {
        return true;
    }
    matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_))
        && field.fields.iter().any(is_required)
}

fn nullable(kind: &str, is_required: bool) -> Value {
    if is_required {
        kind.into()
    } else {
        json!([kind, "null"])
    }
}

fn object(schema: Document) -> Document {
    let mut object = Document::new();
    object.insert("type".into(), "object".into());
    object.insert("additionalProperties".into(), false.into());
    object.extend(schema);
    object
}

fn with(mut base: Document, schema: Value) -> Value {
    if let Value::Object(schema) = schema {
        base.extend(schema);
    }
    Value::Object(base)
}

fn values(options: &[SelectOption]) -> Vec<&str> {
    options.iter().map(SelectOption::value).collect()
}

fn are_supported(options: &[SelectOption], timezones: &[TimezoneOption]) -> bool {
    let options: HashSet<_> = values(options).into_iter().collect();
    let timezones: HashSet<_> = timezones.iter().map(|one| one.value.as_str()).collect();
    options == timezones
}

fn is_same_list(one: &Value, other: &Value, is_same: fn(&Value, &Value) -> bool) -> bool {
    let (Some(one), Some(other)) = (one.as_array(), other.as_array()) else {
        return is_same_shape(one, other);
    };
    let mut left: Vec<_> = other.iter().collect();
    one.len() == other.len()
        && one.iter().all(|one| {
            let found = left.iter().position(|other| is_same(one, other));
            found.map(|index| left.remove(index)).is_some()
        })
}

fn is_same_object(one: &Document, other: &Document, is_map: bool) -> bool {
    let is_left_out = |key: &str| !is_map && key == "description";
    let count = |object: &Document| object.keys().filter(|key| !is_left_out(key)).count();
    let is_same_entry = |(key, one): (&String, &Value)| {
        let Some(other) = other.get(key) else {
            return is_left_out(key);
        };
        match key.as_str() {
            _ if is_map => is_same_shape(one, other),
            "description" => true,
            "const" => one == other,
            "enum" => is_same_list(one, other, |one, other| one == other),
            "anyOf" | "oneOf" | "required" => is_same_list(one, other, is_same_shape),
            "$defs" | "definitions" | "patternProperties" | "properties" => match (one, other) {
                (Value::Object(one), Value::Object(other)) => is_same_object(one, other, true),
                _ => is_same_shape(one, other),
            },
            _ => is_same_shape(one, other),
        }
    };
    count(one) == count(other) && one.iter().all(is_same_entry)
}

fn is_same_shape(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Array(one), Value::Array(other)) => {
            let mut pairs = one.iter().zip(other);
            one.len() == other.len() && pairs.all(|(one, other)| is_same_shape(one, other))
        }
        (Value::Object(one), Value::Object(other)) => is_same_object(one, other, false),
        _ => one == other,
    }
}

fn hash(schema: &Value) -> String {
    let json = to_json(schema).unwrap_or_default();
    Sha256::digest(json)[..4]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect()
}

fn without_block_metadata(schema: &Value) -> Value {
    let mut schema = schema.clone();
    if let Some(properties) = schema["properties"].as_object_mut() {
        properties.shift_remove("blockName");
        properties.shift_remove("id");
        if let Some(kind) = properties.get_mut("blockType") {
            *kind = json!({ "const": kind["const"] });
        }
    }
    if let Some(required) = schema["required"].as_array_mut() {
        required.retain(|key| key != "blockName" && key != "id");
    }
    schema
}

fn name_collision(name: &str) -> Error {
    invalid(format!(
        "interfaceName \"{name}\" is used for different shapes, so one of them would get the wrong type. Give each one a unique interfaceName. See https://payloadcms.com/docs/typescript/generating-types#naming-collisions"
    ))
}

fn accepts_null(schema: &Value) -> Option<bool> {
    if let Some(answer) = schema.as_bool() {
        return Some(answer);
    }
    let kind = &schema["type"];
    let has_null = |values: &Value, null: &Value| {
        values
            .as_array()
            .is_some_and(|values| values.contains(null))
    };
    let is_null = kind == "null" || has_null(kind, &"null".into());
    if !kind.is_null() && !is_null
        || schema["enum"].is_array() && !has_null(&schema["enum"], &Value::Null)
        || schema.get("const").is_some_and(|only| !only.is_null())
    {
        return Some(false);
    }
    if ["$ref", "not", "allOf", "if"]
        .iter()
        .any(|key| schema.get(*key).is_some())
    {
        return None;
    }
    if let Some(any) = schema["anyOf"].as_array() {
        let matches: Vec<_> = any.iter().map(accepts_null).collect();
        if !matches.contains(&Some(true)) {
            return if matches.contains(&None) {
                None
            } else {
                Some(false)
            };
        }
    }
    if let Some(one) = schema["oneOf"].as_array() {
        let matches: Vec<_> = one.iter().map(accepts_null).collect();
        if matches.contains(&None) {
            return None;
        }
        return Some(matches.iter().filter(|one| **one == Some(true)).count() == 1);
    }
    Some(true)
}

pub(super) fn timezones(timezones: &[TimezoneOption]) -> Value {
    let description = "Supported timezones in IANA format.";
    if timezones.is_empty() {
        return json!({ "description": description, "tsType": "never" });
    }
    let values: Vec<_> = timezones.iter().map(|one| one.value.as_str()).collect();
    json!({ "description": description, "enum": values })
}

fn keyed<'a>(slugs: impl Iterator<Item = &'a str>, suffix: &str) -> Value {
    let properties: Document = slugs
        .map(|slug| (slug.to_owned(), reference(&format!("{slug}{suffix}"))))
        .collect();
    closed(properties)
}

fn closed(properties: Document) -> Value {
    let required: Vec<_> = properties.keys().cloned().collect();
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": properties,
        "required": required,
    })
}

impl JsonSchemas for Schemas<'_> {
    fn config(&self) -> &SanitizedConfig {
        self.config
    }

    fn variant(&self) -> SchemaVariant {
        self.variant
    }

    fn purpose(&self) -> Option<SchemaPurpose> {
        self.purpose
    }

    fn id_type(&self, collection: &str) -> &'static str {
        self.id_types.get(collection).copied().unwrap_or("string")
    }

    fn definitions(&mut self) -> &mut Document {
        &mut self.definitions
    }

    fn add_types(&mut self, source: &str) {
        if !self.types.iter().any(|there| there == source) {
            self.types.push(source.into());
        }
    }

    fn fields(&mut self, fields: &[FlattenedField]) -> Result<Document> {
        self.fields_schema(fields)
    }

    fn name_block(&mut self, block: &Block, schema: Value) -> Result<String> {
        self.name_block_schema(block, schema)
    }

    fn name_interface(&mut self, name: &str, schema: &dyn Fn(&str) -> Value) -> Result<String> {
        let mut key = name.to_owned();
        if self.is_input() {
            if let Some(output) = self.definitions.get(name)
                && is_same_shape(output, &schema(name))
            {
                return Ok(key);
            }
            key.push_str("Input");
        }
        self.claim(&key, schema(&key), name)?;
        self.explicit_names.insert(key.clone());
        Ok(key)
    }

    fn is_same_shape(&self, one: &Value, other: &Value) -> bool {
        is_same_shape(one, other)
    }
}

impl<'a> Schemas<'a> {
    pub fn new(config: &'a SanitizedConfig, id_type: IdType, language: &'a str) -> Self {
        let name = |id_type| match id_type {
            IdType::Number => "number",
            IdType::Text => "string",
        };
        let id_types = config
            .collections
            .iter()
            .map(|collection| {
                let own = collection
                    .fields
                    .iter()
                    .find(|field| field.name() == Some("id"));
                let kind = match own.map(|field| &field.kind) {
                    Some(FieldKind::Number(_)) => "number",
                    Some(_) => "string",
                    None => name(id_type),
                };
                (collection.slug.clone(), kind)
            })
            .collect();
        Self {
            config,
            id_type,
            language,
            id_types,
            inlines_blocks: false,
            variant: SchemaVariant::Output,
            purpose: None,
            definitions: Document::new(),
            explicit_names: HashSet::new(),
            select_names: HashSet::new(),
            types: Vec::new(),
        }
    }

    fn is_input(&self) -> bool {
        self.variant == SchemaVariant::Input
    }

    fn describe(&self, label: Option<&Label>) -> Document {
        let text = match label {
            Some(Label::Text(text)) => Some(text),
            Some(Label::Languages(texts)) => texts.get("en").or_else(|| texts.get(self.language)),
            _ => None,
        };
        text.filter(|text| !text.is_empty())
            .map(|text| ("description".to_owned(), text.clone().into()))
            .into_iter()
            .collect()
    }

    fn claim(&mut self, key: &str, schema: Value, name: &str) -> Result<()> {
        match self.definitions.get(key) {
            None => {
                self.definitions.insert(key.into(), schema);
                Ok(())
            }
            Some(there) if is_same_shape(there, &schema) => Ok(()),
            Some(_) => Err(name_collision(name)),
        }
    }

    fn named(&mut self, name: Option<&String>, schema: Value) -> Result<Value> {
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            return Ok(schema);
        };
        let name = self.name_interface(name, &|key| {
            let mut schema = schema.clone();
            if let Some(title) = schema.get_mut("title") {
                *title = key.into();
            }
            schema
        })?;
        Ok(reference(&name))
    }

    fn name_block_schema(&mut self, block: &Block, mut schema: Value) -> Result<String> {
        let explicit = block.interface_name.as_ref();
        let raw = explicit
            .cloned()
            .unwrap_or_else(|| joined_words(&block.slug));
        let digest = hash(&schema);
        if self.is_input()
            && self
                .definitions
                .get(&raw)
                .is_some_and(|there| hash(there) == digest)
        {
            return Ok(raw);
        }
        let base = if self.is_input() {
            format!("{raw}Input")
        } else {
            raw
        };
        if explicit.is_some() {
            self.explicit_names.insert(base.clone());
        }
        let Some(there) = self.definitions.get(&base) else {
            self.definitions.insert(base.clone(), schema);
            return Ok(base);
        };
        if hash(there) == digest {
            return Ok(base);
        }
        if let Some(name) = explicit {
            if is_same_shape(there, &schema) {
                return Ok(base);
            }
            if !is_same_shape(
                &without_block_metadata(there),
                &without_block_metadata(&schema),
            ) {
                return Err(name_collision(name));
            }
        }
        schema["description"] = format!(
            "Multiple blocks resolve to the `{base}` interface with different fields, so a content hash is appended to keep the generated types stable and unambiguous. Set a unique `interfaceName` on the block to choose the name yourself. See https://payloadcms.com/docs/typescript/generating-types#block-interface-name-collisions"
        )
        .into();
        let unique = format!("{base}_{digest}");
        self.definitions.insert(unique.clone(), schema);
        Ok(unique)
    }

    fn block_schema(&mut self, block: &FlattenedBlock) -> Result<Value> {
        let mut fields = self.fields_schema(&block.flattened_fields)?;
        let kind = json!({ "const": block.slug });
        if let Some(properties) = fields["properties"].as_object_mut() {
            properties.insert("blockType".into(), kind);
        }
        if let Some(required) = fields["required"].as_array_mut() {
            required.insert(0, "blockType".into());
        }
        Ok(Value::Object(object(fields)))
    }

    fn relation(&self, collection: &str) -> Value {
        let id = json!({ "type": self.id_type(collection) });
        if self.is_input() {
            id
        } else {
            json!({ "oneOf": [id, reference(collection)] })
        }
    }

    fn relationship(&self, to: &Relation, has_many: bool, is_required: bool) -> Value {
        let polymorphic = |kind: Value| {
            let members: Vec<_> = to
                .collections()
                .iter()
                .map(|collection| {
                    json!({
                        "type": kind,
                        "additionalProperties": false,
                        "properties": {
                            "relationTo": { "const": collection },
                            "value": self.relation(collection),
                        },
                        "required": ["value", "relationTo"],
                    })
                })
                .collect();
            json!({ "oneOf": members })
        };
        match to {
            Relation::Many(_) if has_many => json!({
                "type": nullable("array", is_required),
                "items": polymorphic("object".into()),
            }),
            Relation::Many(_) => polymorphic(nullable("object", is_required)),
            Relation::One(collection) if has_many => json!({
                "type": nullable("array", is_required),
                "items": self.relation(collection),
            }),
            Relation::One(collection) => {
                let id = json!({ "type": nullable(self.id_type(collection), is_required) });
                if self.is_input() {
                    id
                } else {
                    json!({ "oneOf": [id, reference(collection)] })
                }
            }
        }
    }

    fn join(&self, collection: &Relation) -> Value {
        let items = match collection {
            Relation::One(collection) => json!({
                "oneOf": [{ "type": self.id_type(collection) }, reference(collection)],
            }),
            Relation::Many(collections) => {
                let members: Vec<_> = collections
                    .iter()
                    .map(|collection| {
                        json!({
                            "type": "object",
                            "additionalProperties": false,
                            "properties": {
                                "relationTo": { "const": collection },
                                "value": {
                                    "oneOf": [
                                        { "type": self.id_type(collection) },
                                        reference(collection),
                                    ],
                                },
                            },
                            "required": ["collectionSlug", "value"],
                        })
                    })
                    .collect();
                json!({ "oneOf": members })
            }
        };
        json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "docs": { "type": "array", "items": items },
                "hasNextPage": { "type": "boolean" },
                "totalDocs": { "type": "number" },
            },
        })
    }

    fn select(
        &mut self,
        base: Document,
        options: &[SelectOption],
        has_many: bool,
        is_required: bool,
    ) -> Value {
        let options = values(options);
        let mut one = json!({ "type": if has_many { "string".into() } else { nullable("string", is_required) } });
        if !options.is_empty() {
            one["enum"] = json!(options);
        }
        if has_many {
            one = json!({ "type": nullable("array", is_required), "items": one });
        }
        with(base, one)
    }

    fn field_schema(
        &mut self,
        field: &FlattenedField,
        previous: Option<&FlattenedField>,
        is_required: bool,
    ) -> Result<Option<Value>> {
        let base = self.describe(field.base.admin.description.as_ref());
        let list = |kind: &str| json!({ "type": nullable("array", is_required), "items": { "type": kind } });
        let schema = match &field.kind {
            FieldKind::Array(kind) => {
                let items = object(self.fields_schema(&field.fields)?);
                let schema = with(
                    base,
                    json!({ "type": nullable("array", is_required), "items": items }),
                );
                self.named(kind.interface_name.as_ref(), schema)?
            }
            FieldKind::Group(kind) => {
                let schema = with(
                    base,
                    Value::Object(object(self.fields_schema(&field.fields)?)),
                );
                self.named(kind.interface_name.as_ref(), schema)?
            }
            FieldKind::Tab(kind) => {
                let schema = with(
                    base,
                    Value::Object(object(self.fields_schema(&field.fields)?)),
                );
                self.named(kind.interface_name.as_ref(), schema)?
            }
            FieldKind::Blocks(_) => {
                let config = self.config;
                let mut members = Vec::new();
                for block in &field.blocks {
                    let Some(block) = block.resolve(config) else {
                        members.push(json!({}));
                        continue;
                    };
                    let schema = self.block_schema(block)?;
                    members.push(if self.inlines_blocks {
                        schema
                    } else {
                        reference(&self.name_block_schema(block, schema)?)
                    });
                }
                let items = if members.is_empty() {
                    json!({})
                } else {
                    json!({ "oneOf": members })
                };
                with(
                    base,
                    json!({ "type": nullable("array", is_required), "items": items }),
                )
            }
            FieldKind::Checkbox(_) => {
                with(base, json!({ "type": nullable("boolean", is_required) }))
            }
            FieldKind::Code(_)
            | FieldKind::Date(_)
            | FieldKind::Email(_)
            | FieldKind::Slug(_)
            | FieldKind::Textarea(_) => {
                with(base, json!({ "type": nullable("string", is_required) }))
            }
            FieldKind::Join(kind) => with(base, self.join(&kind.collection)),
            FieldKind::Json(kind) => {
                match kind
                    .json_schema
                    .as_ref()
                    .and_then(|json| json.schema.clone())
                {
                    Some(schema) => self.named(kind.interface_name.as_ref(), schema)?,
                    None => with(
                        base,
                        json!({ "type": ["object", "array", "string", "number", "boolean", "null"] }),
                    ),
                }
            }
            FieldKind::Number(kind) if kind.has_many => with(base, list("number")),
            FieldKind::Number(_) => with(base, json!({ "type": nullable("number", is_required) })),
            FieldKind::Text(kind) if kind.has_many => with(base, list("string")),
            FieldKind::Text(_) => with(base, json!({ "type": nullable("string", is_required) })),
            FieldKind::Point(_) => with(
                base,
                json!({
                    "type": nullable("array", is_required),
                    "items": [{ "type": "number" }, { "type": "number" }],
                    "maxItems": 2,
                    "minItems": 2,
                }),
            ),
            FieldKind::Radio(kind) => {
                let options = values(&kind.options);
                let schema = with(
                    base,
                    json!({ "type": nullable("string", is_required), "enum": options }),
                );
                self.named(kind.interface_name.as_ref(), schema)?
            }
            FieldKind::Select(kind) => {
                let is_timezone = matches!(
                    previous.map(|previous| &previous.kind),
                    Some(FieldKind::Date(DateField {
                        timezone: Some(_),
                        ..
                    }))
                ) && field.name().is_some_and(|name| name.contains("_tz"));
                if is_timezone
                    && are_supported(
                        &kind.options,
                        &self.config.admin.timezones.supported_timezones,
                    )
                {
                    reference("supportedTimezones")
                } else {
                    let schema = self.select(base, &kind.options, kind.has_many, is_required);
                    self.named(kind.interface_name.as_ref(), schema)?
                }
            }
            FieldKind::Relationship(kind) => with(
                base,
                self.relationship(&kind.relation_to, kind.has_many, is_required),
            ),
            FieldKind::Upload(kind) => with(
                base,
                self.relationship(&kind.relation_to, kind.has_many, is_required),
            ),
            FieldKind::RichText(kind) => {
                let editor = kind.editor.clone().ok_or_else(|| {
                    Error::configuration(
                        "MissingEditorProp",
                        format!(
                            "RichText field \"{}\" is missing the editor prop",
                            field.name().unwrap_or_default()
                        ),
                    )
                })?;
                with(base, editor.json_schema(self, field, is_required)?)
            }
            FieldKind::Collapsible(_)
            | FieldKind::Row(_)
            | FieldKind::Tabs(_)
            | FieldKind::Ui(_) => {
                return Ok(None);
            }
        };
        Ok(Some(schema))
    }

    fn fields_schema(&mut self, fields: &[FlattenedField]) -> Result<Document> {
        let mut properties = Document::new();
        let mut required = Vec::new();
        for (index, field) in fields.iter().enumerate() {
            if self.is_input()
                && (matches!(field.kind, FieldKind::Join(_)) || field.virtual_field.is_some())
            {
                continue;
            }
            let is_required = field.affects_data() && is_required(field);
            let previous = index.checked_sub(1).and_then(|index| fields.get(index));
            let Some(mut schema) = self.field_schema(field, previous, is_required)? else {
                continue;
            };
            for change in &field.base.json_schema_overrides {
                schema = change.call(JsonSchemaArgs {
                    json_schema: schema,
                    variant: self.variant,
                });
            }
            let Some(name) = field.name().filter(|_| field.affects_data()) else {
                continue;
            };
            let may_be_left_out = self.is_input() && field.default_value.is_some();
            if is_required
                && !may_be_left_out
                && schema["required"] != Value::Bool(false)
                && !required.iter().any(|there| there == name)
            {
                required.push(name.to_owned());
            }
            if self.is_input() && self.purpose != Some(SchemaPurpose::Discovery) && !is_required {
                let own = match &field.kind {
                    FieldKind::Json(kind) => kind
                        .json_schema
                        .as_ref()
                        .and_then(|json| json.schema.as_ref()),
                    FieldKind::RichText(_) => Some(&schema),
                    _ => None,
                };
                if own.is_some_and(|own| accepts_null(own) != Some(true)) {
                    schema = json!({ "anyOf": [schema, { "type": "null" }] });
                }
            }
            properties.insert(name.into(), schema);
        }
        let mut document = Document::new();
        document.insert("properties".into(), Value::Object(properties));
        document.insert("required".into(), json!(required));
        Ok(document)
    }

    fn entity(&mut self, entity: &EntityConfig) -> Result<Value> {
        let (interface, description, auth, has_timestamps) = match entity {
            EntityConfig::Collection(collection) => (
                collection.typescript.as_ref(),
                collection.admin.description.as_ref(),
                collection.auth.get(),
                collection.timestamps,
            ),
            EntityConfig::Global(global) => (
                global.typescript.as_ref(),
                global.admin.description.as_ref(),
                None,
                false,
            ),
        };
        let mut title = interface
            .and_then(|typescript| typescript.interface.clone())
            .unwrap_or_else(|| singular_name(entity.slug()));
        if self.is_input() {
            title.push_str("Input");
        }
        let mut fields = entity.flattened_fields().to_vec();
        let own_id = fields.iter_mut().find(|field| {
            field.name() == Some("id")
                && !matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_))
        });
        match own_id {
            Some(id) => id.field.base.required = true,
            None => {
                let id = match self.id_type {
                    IdType::Number => cargohold_contracts::number("id").required().into(),
                    IdType::Text => Field::from(text("id").required()),
                };
                fields.insert(0, FlattenedField::new(id));
            }
        }
        let is_timestamp =
            |field: &FlattenedField| matches!(field.name(), Some("createdAt" | "updatedAt"));
        if self.is_input() {
            fields.retain(|field| !is_timestamp(field));
        } else if has_timestamps {
            for field in fields.iter_mut().filter(|field| is_timestamp(field)) {
                field.field.base.required = true;
            }
        }
        if auth.is_some_and(has_password) {
            fields.push(FlattenedField::new(text("password")));
        }
        let mut schema = self.fields_schema(&fields)?;
        if let Some(required) = schema["required"].as_array_mut() {
            if self.is_input() {
                required.retain(|name| name != "id");
            } else if auth.is_some() {
                required.push("collection".into());
            }
        }
        if auth.is_some()
            && !self.is_input()
            && let Some(properties) = schema["properties"].as_object_mut()
        {
            let own = json!({ "type": "string", "enum": [entity.slug()] });
            properties.insert("collection".into(), own);
        }
        let mut entity = object(Document::from_iter([("title".to_owned(), title.into())]));
        entity.extend(schema);
        entity.extend(self.describe(description));
        Ok(Value::Object(entity))
    }

    fn select_schema(&mut self, fields: &[FlattenedField]) -> Value {
        let either = |schema: Value| json!({ "oneOf": [{ "type": "boolean" }, schema] });
        let mut properties = Document::new();
        for field in fields {
            let schema = match &field.kind {
                FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_) => {
                    let name = match &field.kind {
                        FieldKind::Array(kind) => &kind.interface_name,
                        FieldKind::Group(kind) => &kind.interface_name,
                        FieldKind::Tab(kind) => &kind.interface_name,
                        _ => &None,
                    };
                    let schema = self.select_schema(&field.fields);
                    either(self.named_select(name.as_ref(), schema))
                }
                FieldKind::Blocks(_) => {
                    let mut blocks = Document::new();
                    for block in &field.blocks {
                        if let cargohold_contracts::FlattenedBlockRef::Block(block) = block {
                            let schema = self.select_schema(&block.flattened_fields);
                            let schema = self.named_select(block.interface_name.as_ref(), schema);
                            blocks.insert(block.slug.clone(), either(schema));
                        }
                    }
                    either(json!({
                        "type": "object",
                        "additionalProperties": false,
                        "properties": blocks,
                    }))
                }
                _ => json!({ "type": "boolean" }),
            };
            properties.insert(field.name().unwrap_or_default().into(), schema);
        }
        json!({ "type": "object", "additionalProperties": false, "properties": properties })
    }

    fn named_select(&mut self, name: Option<&String>, schema: Value) -> Value {
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            return schema;
        };
        let name = format!("{name}_select");
        self.definitions.insert(name.clone(), schema);
        self.select_names.insert(name.clone());
        reference(&name)
    }

    fn widget(&mut self, widget: &Widget) -> Result<Value> {
        let data = if widget.fields.is_empty() {
            json!({ "type": "object", "additionalProperties": true })
        } else {
            Value::Object(object(self.fields_schema(&flatten_fields(&widget.fields))?))
        };
        let position = |width: Option<WidgetWidth>, other| {
            width
                .and_then(|width| WIDTHS.iter().position(|one| *one == width))
                .unwrap_or(other)
        };
        let (least, most) = (position(widget.min_width, 0), position(widget.max_width, 5));
        let widths = if least > most {
            &WIDTHS[..]
        } else {
            &WIDTHS[least..=most]
        };
        Ok(json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "data": data,
                "width": { "type": "string", "enum": widths },
            },
            "required": ["width"],
        }))
    }

    fn job(&mut self, parts: &[(&str, Option<&[Field]>)]) -> Result<Value> {
        let mut properties = Document::new();
        let mut required = Vec::new();
        for (name, fields) in parts {
            let schema = match fields.filter(|fields| !fields.is_empty()) {
                Some(fields) => {
                    required.push(*name);
                    Value::Object(object(self.fields_schema(&flatten_fields(fields))?))
                }
                None => json!({}),
            };
            properties.insert((*name).into(), schema);
        }
        Ok(json!({
            "type": "object",
            "additionalProperties": false,
            "properties": properties,
            "required": required,
        }))
    }

    fn jobs(&mut self) -> Result<(Document, Value)> {
        let jobs = &self.config.jobs;
        let mut definitions = Document::new();
        let (mut tasks, mut workflows) = (Document::new(), Document::new());
        for task in &jobs.tasks {
            let schema = self.job(&[
                ("input", Some(&task.input_schema)),
                ("output", Some(&task.output_schema)),
            ])?;
            let name = task
                .interface_name
                .clone()
                .unwrap_or_else(|| format!("Task{}", capitalized(&task.slug)));
            tasks.insert(task.slug.clone(), reference(&name));
            definitions.insert(name, schema);
        }
        for workflow in &jobs.workflows {
            let schema = self.job(&[("input", Some(&workflow.input_schema))])?;
            let name = workflow
                .interface_name
                .clone()
                .unwrap_or_else(|| format!("Workflow{}", capitalized(&workflow.slug)));
            workflows.insert(workflow.slug.clone(), reference(&name));
            definitions.insert(name, schema);
        }
        if !tasks.is_empty() {
            let inline = json!({
                "type": "object",
                "additionalProperties": false,
                "properties": { "input": {}, "output": {} },
                "required": ["input", "output"],
            });
            tasks.insert("inline".into(), inline);
        }
        let list = |entries: Document| {
            if entries.is_empty() {
                json!({})
            } else {
                closed(entries)
            }
        };
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": { "tasks": list(tasks), "workflows": list(workflows) },
            "required": ["tasks", "workflows"],
        });
        Ok((definitions, schema))
    }

    fn check_names(&self, entities: &[EntityConfig], generated: &Document) -> Result<()> {
        for entity in entities {
            let kind = match entity {
                EntityConfig::Collection(_) => "collection",
                EntityConfig::Global(_) => "global",
            };
            for key in [entity.slug().to_owned(), format!("{}_input", entity.slug())] {
                let title = generated
                    .get(&key)
                    .and_then(|schema| schema["title"].as_str());
                if let Some(title) = title.filter(|title| self.explicit_names.contains(*title)) {
                    return Err(invalid(format!(
                        "interfaceName \"{title}\" is also the interface name of the \"{}\" {kind}, so one of them would be renamed. Give the field a different interfaceName. See https://payloadcms.com/docs/typescript/generating-types#naming-collisions",
                        entity.slug(),
                    )));
                }
            }
        }
        let declared = self
            .types
            .iter()
            .flat_map(|source| source.lines())
            .filter_map(|line| {
                let line = line.strip_prefix("export ")?;
                let line = line
                    .strip_prefix("interface ")
                    .or_else(|| line.strip_prefix("type "))?;
                line.split(|char: char| !char.is_ascii_alphanumeric() && !"_$".contains(char))
                    .next()
            });
        let taken: HashSet<_> = ["Config", "supportedTimezones"]
            .into_iter()
            .chain(generated.keys().map(String::as_str))
            .chain(self.select_names.iter().map(String::as_str))
            .chain(declared)
            .collect();
        match self
            .explicit_names
            .iter()
            .find(|name| taken.contains(name.as_str()))
        {
            Some(name) => Err(invalid(format!(
                "interfaceName \"{name}\" is also the name of a type or definition that Payload generates, so one of them would be replaced. Give the field a different interfaceName. See https://payloadcms.com/docs/typescript/generating-types#naming-collisions"
            ))),
            None => Ok(()),
        }
    }

    pub fn whole(&mut self) -> Result<Value> {
        let config = self.config;
        let has_input = config.typescript.generate_input_types;
        let globals = config.globals.iter().cloned().map(EntityConfig::Global);
        let collections = config
            .collections
            .iter()
            .cloned()
            .map(EntityConfig::Collection);
        let entities: Vec<_> = globals.chain(collections).collect();
        let mut generated = Document::new();
        for entity in &entities {
            let slug = entity.slug();
            generated.insert(slug.into(), self.entity(entity)?);
            if has_input {
                self.variant = SchemaVariant::Input;
                let input = self.entity(entity);
                self.variant = SchemaVariant::Output;
                generated.insert(format!("{slug}_input"), input?);
            }
            let mut select = self.select_schema(entity.flattened_fields());
            if matches!(entity, EntityConfig::Global(_)) {
                select["properties"]["globalType"] = json!({ "type": "boolean" });
            }
            generated.insert(format!("{slug}_select"), select);
        }
        let mut widgets = Document::new();
        for widget in &config.admin.dashboard.widgets {
            let name = format!("{}_widget", widget.slug);
            widgets.insert(widget.slug.clone(), reference(&name));
            let schema = self.widget(widget)?;
            generated.insert(name, schema);
        }
        let logins: Vec<_> = config
            .collections
            .iter()
            .filter(|collection| collection.auth.is_enabled())
            .collect();
        let operations: Document = logins
            .iter()
            .map(|collection| (collection.slug.clone(), login_operations(collection)))
            .collect();
        let (jobs, jobs_schema) = self.jobs()?;
        let mut blocks = Document::new();
        for block in &config.blocks {
            let schema = self.block_schema(block)?;
            let name = self.name_block_schema(block, schema)?;
            blocks.insert(block.slug.clone(), reference(&name));
        }
        let mut names = generated.clone();
        names.insert("auth".into(), Value::Null);
        names.extend(jobs.clone());
        self.check_names(&entities, &names)?;

        let mut definitions = Document::new();
        definitions.insert(
            "supportedTimezones".into(),
            timezones(&config.admin.timezones.supported_timezones),
        );
        definitions.extend(generated);
        definitions.extend(std::mem::take(&mut self.definitions));
        definitions.insert("auth".into(), Value::Object(operations));
        definitions.extend(jobs);

        let collection_slugs = || config.collections.iter().map(|one| one.slug.as_str());
        let global_slugs = || config.globals.iter().map(|one| one.slug.as_str());
        let id = match self.id_type {
            IdType::Number => "number",
            IdType::Text => "string",
        };
        let codes: Option<Vec<_>> = config.localization.as_ref().map(|localization| {
            localization
                .locales
                .iter()
                .map(|one| one.code.as_str())
                .collect()
        });
        let mut properties = Document::new();
        let mut add = |name: &str, schema: Value| properties.insert(name.into(), schema);
        add("auth", keyed_logins(&logins));
        add("blocks", closed(blocks));
        add("collections", keyed(collection_slugs(), ""));
        add("collectionsJoins", joins(&config.collections));
        add("collectionsSelect", keyed(collection_slugs(), "_select"));
        add(
            "db",
            json!({
                "type": "object",
                "additionalProperties": false,
                "properties": { "defaultIDType": { "type": id } },
                "required": ["defaultIDType"],
            }),
        );
        add(
            "fallbackLocale",
            codes.as_ref().map_or_else(
                || json!({ "type": "null" }),
                |codes| {
                    json!({
                        "oneOf": [
                            { "type": "string", "enum": ["false", "none", "null"] },
                            { "type": "boolean", "enum": [false] },
                            { "type": "null" },
                            { "type": "string", "enum": codes },
                            { "type": "array", "items": { "type": "string", "enum": codes } },
                        ],
                    })
                },
            ),
        );
        add("globals", keyed(global_slugs(), ""));
        add("globalsSelect", keyed(global_slugs(), "_select"));
        add(
            "locale",
            codes.map_or_else(
                || json!({ "type": "null" }),
                |codes| json!({ "type": "string", "enum": codes }),
            ),
        );
        add("widgets", closed(widgets));
        if has_input {
            add("collectionsInput", keyed(collection_slugs(), "_input"));
            add("globalsInput", keyed(global_slugs(), "_input"));
        }
        let is_strict = config.typescript.strict_draft_types;
        if is_strict {
            add(
                "strictDraftTypes",
                json!({ "type": "boolean", "const": true }),
            );
        }
        let users: Vec<_> = logins.iter().map(|one| reference(&one.slug)).collect();
        add("user", json!({ "oneOf": users }));
        add("jobs", jobs_schema);
        let required: Vec<_> = [
            "user",
            "locale",
            "fallbackLocale",
            "collections",
            "collectionsSelect",
            "collectionsJoins",
            "globalsSelect",
        ]
        .into_iter()
        .chain(
            ["collectionsInput", "globalsInput"]
                .into_iter()
                .filter(|_| has_input),
        )
        .chain(is_strict.then_some("strictDraftTypes"))
        .chain(["globals", "auth", "db", "jobs", "blocks", "widgets"])
        .collect();
        Ok(json!({
            "$defs": definitions,
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "additionalProperties": false,
            "type": "object",
            "properties": properties,
            "required": required,
            "title": "Config",
        }))
    }

    pub fn alone(
        mut self,
        entity: &EntityConfig,
        variant: SchemaVariant,
        purpose: Option<SchemaPurpose>,
    ) -> Result<Value> {
        self.inlines_blocks = true;
        self.variant = variant;
        self.purpose = purpose;
        let entity = self.entity(entity)?;
        let supported = &self.config.admin.timezones.supported_timezones;
        let reference = "#/$defs/supportedTimezones";
        if !supported.is_empty()
            && (has_reference(&entity, reference)
                || self
                    .definitions
                    .values()
                    .any(|one| has_reference(one, reference)))
        {
            self.definitions
                .insert("supportedTimezones".into(), timezones(supported));
        }
        let mut schema = Document::from_iter([(
            "$schema".to_owned(),
            "https://json-schema.org/draft/2020-12/schema".into(),
        )]);
        schema.extend(entity.as_object().cloned().unwrap_or_default());
        schema.insert("$defs".into(), Value::Object(self.definitions));
        Ok(Value::Object(schema))
    }
}

fn has_reference(schema: &Value, reference: &str) -> bool {
    match schema {
        Value::Array(values) => values.iter().any(|value| has_reference(value, reference)),
        Value::Object(entries) => {
            entries.get("$ref").is_some_and(|there| there == reference)
                || entries
                    .values()
                    .any(|value| has_reference(value, reference))
        }
        _ => false,
    }
}

fn has_password(auth: &Auth) -> bool {
    match &auth.disable_local_strategy {
        Toggle::Enabled(options) => options.enable_fields,
        _ => true,
    }
}

fn keyed_logins(logins: &[&Arc<SanitizedCollection>]) -> Value {
    let properties = logins
        .iter()
        .map(|one| (one.slug.clone(), reference(&format!("auth/{}", one.slug))));
    closed(properties.collect())
}

fn joins(collections: &[Arc<SanitizedCollection>]) -> Value {
    let mut all = Document::new();
    for collection in collections {
        let mut properties = Document::new();
        for (slug, joins) in &collection.joins {
            for join in joins {
                let schema = json!({ "type": "string", "enum": [slug] });
                properties.insert(join.join_path.clone(), schema);
            }
        }
        for join in &collection.polymorphic_joins {
            if let FieldKind::Join(kind) = &join.field.kind {
                let schema = json!({ "type": "string", "enum": kind.collection.collections() });
                properties.insert(join.join_path.clone(), schema);
            }
        }
        if !properties.is_empty() {
            all.insert(collection.slug.clone(), closed(properties));
        }
    }
    closed(all)
}

fn login_operations(collection: &SanitizedCollection) -> Value {
    let username = collection
        .auth
        .get()
        .and_then(|auth| auth.login_with_username.get())
        .copied();
    let fields = |names: &[&str], required: &[&str]| {
        let properties: Document = names
            .iter()
            .map(|name| {
                (
                    (*name).to_owned(),
                    json!({ "type": "string", "required": false }),
                )
            })
            .collect();
        json!({ "additionalProperties": false, "properties": properties, "required": required })
    };
    let same = |names: &[&str]| fields(names, names);
    let either =
        |one: Value, other: Value| json!({ "additionalProperties": false, "oneOf": [one, other] });
    let (unlock, login, register) = match username {
        None => {
            let both = same(&["email", "password"]);
            (both.clone(), both.clone(), both)
        }
        Some(options) => {
            let LoginWithUsername {
                allow_email_login,
                require_email,
                require_username,
            } = options;
            let by_name = fields(&["password", "username"], &["username", "password"]);
            let (unlock, login) = if allow_email_login {
                (
                    either(same(&["email"]), same(&["username"])),
                    either(same(&["email", "password"]), by_name),
                )
            } else {
                (same(&["username"]), by_name)
            };
            let mut required = vec!["password"];
            required.extend(require_email.then_some("email"));
            required.extend(require_username.then_some("username"));
            let mut names = vec!["password", "username"];
            names.extend((require_email || allow_email_login).then_some("email"));
            (unlock, login, fields(&names, &required))
        }
    };
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "forgotPassword": unlock,
            "login": login,
            "registerFirstUser": register,
            "unlock": unlock,
        },
        "required": ["forgotPassword", "login", "registerFirstUser", "unlock"],
        "title": format!("{}AuthOperations", singular_name(&collection.slug)),
    })
}
