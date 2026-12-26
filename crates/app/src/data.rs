use std::sync::Arc;

use cargohold_contracts::{
    AllOr, Document, EntityConfig, Error, FieldKind, FieldPermissions, FieldsPermissions, FindById,
    FlattenedBlock, FlattenedBlockRef, FlattenedField, Hidden, IdType, Req, Result,
    SanitizedConfig, SchemaPurpose, Value, Virtual, js_number, json,
};
use cargohold_fields::{
    check_schema,
    js::{is_number, to_number},
};
use tracing::error;

use crate::{check_input, input_schema, system::INSTRUCTIONS};

const ADDED: &str = "additionalInstructions";

pub struct DataCall {
    pub args: Document,
    pub entity: Option<EntityConfig>,
    pub req: Req,
    pub slug: String,
    is_version: bool,
}

impl DataCall {
    pub fn new(req: Req, name: &str, slug: &str, args: Document) -> Self {
        let config = &req.cms.config;
        let entity = match name.contains("Global") {
            true => config.global(slug).cloned().map(EntityConfig::Global),
            false => config
                .collection(slug)
                .cloned()
                .map(EntityConfig::Collection),
        };
        Self {
            args,
            entity,
            is_version: name.contains("Version"),
            req,
            slug: slug.into(),
        }
    }

    fn id_type(&self) -> IdType {
        match &self.entity {
            Some(EntityConfig::Collection(collection)) if !self.is_version => {
                collection.custom_id_type
            }
            _ => None,
        }
        .unwrap_or_else(|| self.req.cms.db.default_id_type())
    }

    pub fn flag(&self, name: &str) -> bool {
        self.args.get(name) == Some(&Value::Bool(true))
    }

    pub fn id(&self) -> Option<Value> {
        let id = self.args.get("id").filter(|id| !id.is_null())?;
        Some(match (self.id_type(), id) {
            (IdType::Number, id) if is_number(id) => js_number(to_number(id)),
            (IdType::Text, Value::Number(number)) => number.to_string().into(),
            (_, id) => id.clone(),
        })
    }

    pub fn operation(&self, changes: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
        let mut args = self.args.clone();
        args.insert("collection".into(), self.slug.as_str().into());
        args.insert("global".into(), self.slug.as_str().into());
        for (name, value) in changes {
            args.insert(name.into(), value);
        }
        if let Some(id) = self.id() {
            args.insert("id".into(), id);
        }
        args.retain(|_, value| !value.is_null());
        args.into()
    }

    pub fn returned(&self) -> Value {
        match self.flag("returning") {
            true => self.args.get("select").cloned().unwrap_or_default(),
            false => json!({ "id": true }),
        }
    }

    pub fn validates_drafts(&self) -> bool {
        match &self.entity {
            Some(EntityConfig::Collection(collection)) => collection
                .versions
                .get()
                .and_then(|versions| versions.drafts.get())
                .is_some_and(|drafts| drafts.validate),
            _ => true,
        }
    }

    pub fn schema(&self) -> Result<Option<Value>> {
        let entity = self.entity.as_ref();
        entity.map(|entity| self.schema_of(entity)).transpose()
    }

    pub fn schema_of(&self, entity: &EntityConfig) -> Result<Value> {
        let id_type = self.req.cms.db.default_id_type();
        input_schema(
            &self.req.cms.config,
            id_type,
            entity,
            SchemaPurpose::Discovery,
        )
    }

    pub fn data(&self, data: &Value, is_partial: bool) -> Result<Document> {
        let mut data = data.as_object().cloned().unwrap_or_default();
        let Some(entity) = &self.entity else {
            return Ok(data);
        };
        let stripped = entity
            .flattened_fields()
            .iter()
            .filter(|field| !matches!(field.virtual_field, None | Some(Virtual::Unstored(false))));
        for name in stripped.filter_map(|field| field.name.as_ref()) {
            data.shift_remove(name);
        }
        let cms = &self.req.cms;
        let id_type = cms.db.default_id_type();
        check_input(
            &cms.config,
            id_type,
            &self.req.i18n,
            entity,
            is_partial,
            &data,
        )?;
        Ok(match points(data.into()) {
            Value::Object(data) => data,
            _ => Document::new(),
        })
    }

    pub fn upload(&self) -> Value {
        let upload = match &self.entity {
            Some(EntityConfig::Collection(collection)) => collection.upload.get(),
            _ => None,
        };
        let Some(upload) = upload else {
            return json!({ "enabled": false });
        };
        let mut answer = json!({
            "enabled": true,
            "filesRequiredOnCreate": upload.files_required_on_create != Some(false),
            "mimeTypes": match upload.mime_types.is_empty() {
                true => json!(["*/*"]),
                false => json!(upload.mime_types),
            },
        });
        if let Some(size) = self.req.cms.config.upload.limits.get("fileSize") {
            answer["maxFileSize"] = size.clone();
        }
        answer
    }

    pub async fn instructions(&self, override_access: bool) -> String {
        let (kind, configured, hidden) = match &self.entity {
            Some(EntityConfig::Collection(collection)) => (
                "collection",
                &collection.llm_instructions,
                &collection.admin.hidden,
            ),
            Some(EntityConfig::Global(global)) => {
                ("global", &global.llm_instructions, &global.admin.hidden)
            }
            None => return String::new(),
        };
        let configured = configured.clone().unwrap_or_default();
        if matches!(hidden, Some(Hidden::Always(true)))
            || (kind == "collection" && self.slug == INSTRUCTIONS)
            || (!override_access && self.req.user.is_none())
        {
            return configured;
        }
        let added = match self.added_instructions(kind, override_access).await {
            Ok(added) => added,
            Err(error) => {
                let slug = &self.slug;
                error!("Failed to read LLM instructions for {kind} \"{slug}\". {error}");
                return configured;
            }
        };
        let mut parts = vec![configured, added];
        parts.retain(|part| !part.is_empty());
        parts.join("\n\n")
    }

    async fn added_instructions(&self, kind: &str, override_access: bool) -> Result<String> {
        let Some(collection) = self.req.cms.config.collection(INSTRUCTIONS) else {
            return Ok(String::new());
        };
        let find = FindById::new(INSTRUCTIONS, format!("{kind}-{}", self.slug))
            .depth(0)
            .disable_errors(true)
            .override_access(override_access);
        let read = &self.req.cms.operations.read;
        let saved = read.find_by_id(self.req.clone(), find).await?;
        let is_added = |field: &&FlattenedField| field.name.as_deref() == Some(ADDED);
        let field = collection.flattened_fields.iter().find(is_added);
        let editor = field.and_then(|field| match &field.kind {
            FieldKind::RichText(kind) => kind.editor.as_ref(),
            _ => None,
        });
        Ok(
            match (saved.as_ref().and_then(|saved| saved.get(ADDED)), editor) {
                (Some(Value::String(text)), _) => text.clone(),
                (Some(value), Some(editor)) if !value.is_null() => editor.write_markdown(value)?,
                _ => String::new(),
            },
        )
    }
}

pub fn validation_errors(error: &Error) -> Value {
    let data = error.data.as_ref();
    data.map(|data| data["errors"].clone()).unwrap_or_default()
}

fn points(value: Value) -> Value {
    match value {
        Value::Array(items) => items.into_iter().map(points).collect(),
        Value::Object(object) => {
            let number = |name: &str| object.get(name).filter(|value| value.is_number());
            if let (Some(longitude), Some(latitude)) = (number("longitude"), number("latitude")) {
                return json!([longitude, latitude]);
            }
            let object = object.into_iter();
            object
                .map(|(key, value)| (key, points(value)))
                .collect::<Document>()
                .into()
        }
        value => value,
    }
}

#[derive(Clone, Copy)]
struct Writable {
    create: bool,
    update: bool,
}

struct WritableFields<'a> {
    config: &'a SanitizedConfig,
}

impl WritableFields<'_> {
    fn block(
        &self,
        block: &FlattenedBlockRef,
        permissions: Option<&AllOr<FieldPermissions>>,
        parent: Writable,
    ) -> Option<FlattenedBlockRef> {
        let block = block.resolve(self.config)?;
        let all = Some(&AllOr::All);
        let fields = match permissions {
            None => None,
            Some(AllOr::All) => all,
            Some(AllOr::Some(permissions)) => match &permissions.blocks {
                None => None,
                Some(AllOr::All) => all,
                Some(AllOr::Some(blocks)) => match blocks.get(&block.slug) {
                    None => None,
                    Some(AllOr::All) => all,
                    Some(AllOr::Some(block)) => block.fields.as_ref(),
                },
            },
        };
        let flattened_fields = self.fields(&block.flattened_fields, fields, parent);
        Some(FlattenedBlockRef::Block(Arc::new(FlattenedBlock {
            flattened_fields,
            ..FlattenedBlock::clone(block)
        })))
    }

    fn fields(
        &self,
        fields: &[FlattenedField],
        permissions: Option<&AllOr<FieldsPermissions>>,
        parent: Writable,
    ) -> Vec<FlattenedField> {
        let mut writable = Vec::new();
        for field in fields {
            let permissions = match permissions {
                None => None,
                Some(AllOr::All) => Some(&AllOr::All),
                Some(AllOr::Some(fields)) => field.name().and_then(|name| fields.get(name)),
            };
            let may = match permissions {
                None => continue,
                Some(AllOr::All) => parent,
                Some(AllOr::Some(permissions)) => Writable {
                    create: parent.create && permissions.create,
                    update: parent.update && permissions.update,
                },
            };
            if !may.create && !may.update {
                continue;
            }
            let mut field = field.clone();
            match &field.kind {
                FieldKind::Blocks(_) => {
                    let blocks = field.blocks.iter();
                    field.blocks = blocks
                        .filter_map(|block| self.block(block, permissions, may))
                        .collect();
                    if field.blocks.is_empty() {
                        continue;
                    }
                }
                FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_) => {
                    let nested = match permissions {
                        Some(AllOr::Some(permissions)) => permissions.fields.as_ref(),
                        _ => Some(&AllOr::All),
                    };
                    field.fields = self.fields(&field.fields, nested, may);
                }
                _ => {}
            }
            writable.push(field);
        }
        writable
    }
}

pub fn only_writable(
    config: &SanitizedConfig,
    entity: &EntityConfig,
    create: bool,
    update: bool,
    fields: Option<&AllOr<FieldsPermissions>>,
) -> EntityConfig {
    let parent = Writable { create, update };
    let filter = WritableFields { config };
    let flattened_fields = filter.fields(entity.flattened_fields(), fields, parent);
    match entity.clone() {
        EntityConfig::Collection(collection) => {
            let mut collection = Arc::unwrap_or_clone(collection);
            collection.flattened_fields = flattened_fields;
            EntityConfig::Collection(Arc::new(collection))
        }
        EntityConfig::Global(global) => {
            let mut global = Arc::unwrap_or_clone(global);
            global.flattened_fields = flattened_fields;
            EntityConfig::Global(Arc::new(global))
        }
    }
}

fn with_zod_types(schema: &Value) -> Value {
    let object = match schema {
        Value::Array(items) => return items.iter().map(with_zod_types).collect(),
        Value::Object(object) => object,
        schema => return schema.clone(),
    };
    let mut typed: Document = object
        .iter()
        .filter(|(key, _)| *key != "type" || !object.contains_key("anyOf"))
        .map(|(key, value)| (key.clone(), with_zod_types(value)))
        .collect();
    let names = match typed.shift_remove("propertyNames") {
        Some(names) => names,
        None => return typed.into(),
    };
    if let Some(names) = names["enum"].as_array() {
        let value = typed.get("additionalProperties").cloned();
        let names = names.iter().filter_map(Value::as_str);
        let properties: Document = names
            .map(|name| (name.into(), value.clone().unwrap_or_default()))
            .collect();
        typed.insert("properties".into(), properties.into());
        typed.insert("additionalProperties".into(), false.into());
    } else {
        typed.insert("type".into(), "record".into());
    }
    typed.into()
}

fn refine(name: &str, args: &Value) -> Vec<(String, String)> {
    let has = |field: &str| args.get(field).is_some_and(|value| !value.is_null());
    let mut issues = Vec::new();
    if ["deleteDocuments", "updateDocument"].contains(&name) && !has("id") && !has("where") {
        let message = "Either id or where must be provided.";
        issues.push(("id".into(), message.into()));
    }
    if ["createDocuments", "updateDocument"].contains(&name)
        && has("select")
        && args.get("returning") != Some(&Value::Bool(true))
    {
        let message = "select requires returning to be true.";
        issues.push(("select".into(), message.into()));
    }
    issues
}

pub fn check_args(
    builtin: Option<&str>,
    schema: &Value,
    args: &Value,
) -> Result<Result<Value, Vec<(String, String)>>> {
    let checked = check_schema(&with_zod_types(schema), Some(args))?;
    let args = if checked.is_aborted() {
        Value::Null
    } else {
        checked.value.unwrap_or_default()
    };
    let issues = checked.issues.into_iter().map(|issue| {
        let path: Vec<_> = issue.path.iter().map(ToString::to_string).collect();
        (path.join("."), issue.message)
    });
    let mut issues: Vec<_> = issues.collect();
    if let Some(name) = builtin.filter(|_| args.is_object()) {
        issues.extend(refine(name, &args));
    }
    Ok(if issues.is_empty() {
        Ok(args)
    } else {
        Err(issues)
    })
}
