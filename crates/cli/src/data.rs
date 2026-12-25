use cargohold_app::{check_input, input_schema};
use cargohold_contracts::{
    Cms, CommandArgs, CommandOutput, Count, CountGlobalVersions, CountVersions, Create, Delete,
    DeleteById, Document, DocumentExt, Duplicate, EntityConfig, Error, FieldKind, File, Find,
    FindById, FindDistinct, FindGlobal, FindGlobalVersionById, FindGlobalVersions, FindVersionById,
    FindVersions, FlattenedField, Hidden, IdType, Req, RequestOptions, RestoreGlobalVersion,
    RestoreVersion, Result, SchemaPurpose, Update, UpdateById, UpdateGlobal, Value, Virtual,
    js_number, json,
};
use cargohold_files::{file_at, file_from_url};
use cargohold_local_api::LocalApi;

use cargohold_fields::js::{is_number, to_number};

struct Input {
    args: Document,
    cms: Cms,
    entity: Option<EntityConfig>,
    is_version: bool,
    req: Req,
    slug: String,
}

impl Input {
    async fn new(args: &CommandArgs, command: &str) -> Result<Self> {
        let cms = args.cms().await?;
        let slug = args.args.text("slug").unwrap_or_default().to_owned();
        let entity = match command.contains("Global") {
            true => cms.config.global(&slug).cloned().map(EntityConfig::Global),
            false => {
                let collection = cms.config.collection(&slug).cloned();
                collection.map(EntityConfig::Collection)
            }
        };
        Ok(Self {
            args: args.args.clone(),
            entity,
            is_version: command.contains("Version"),
            req: cms.request(RequestOptions::default()),
            cms,
            slug,
        })
    }

    fn id_type(&self) -> IdType {
        match &self.entity {
            Some(EntityConfig::Collection(collection)) if !self.is_version => {
                collection.custom_id_type
            }
            _ => None,
        }
        .unwrap_or_else(|| self.cms.db.default_id_type())
    }

    fn flag(&self, name: &str) -> bool {
        self.args.get(name) == Some(&Value::Bool(true))
    }

    fn id(&self) -> Option<Value> {
        let id = self.args.get("id").filter(|id| !id.is_null())?;
        Some(match (self.id_type(), id) {
            (IdType::Number, id) if is_number(id) => js_number(to_number(id)),
            (IdType::Text, Value::Number(number)) => number.to_string().into(),
            (_, id) => id.clone(),
        })
    }

    fn operation(&self, changes: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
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

    fn returned(&self) -> Value {
        match self.flag("returning") {
            true => self.args.get("select").cloned().unwrap_or_default(),
            false => json!({ "id": true }),
        }
    }

    fn schema(&self) -> Result<Option<Value>> {
        let config = &self.cms.config;
        let id_type = self.cms.db.default_id_type();
        self.entity
            .as_ref()
            .map(|entity| input_schema(config, id_type, entity, SchemaPurpose::Discovery))
            .transpose()
    }

    fn data(&self, data: &Value, is_partial: bool) -> Result<Document> {
        let mut data = data.as_object().cloned().unwrap_or_default();
        let Some(entity) = &self.entity else {
            return Ok(data);
        };
        let fields: &[FlattenedField] = match entity {
            EntityConfig::Collection(collection) => &collection.flattened_fields,
            EntityConfig::Global(global) => &global.flattened_fields,
        };
        let stripped = fields
            .iter()
            .filter(|field| !matches!(field.virtual_field, None | Some(Virtual::Unstored(false))));
        for name in stripped.filter_map(|field| field.name.as_ref()) {
            data.shift_remove(name);
        }
        let id_type = self.cms.db.default_id_type();
        let config = &self.cms.config;
        check_input(config, id_type, &self.req.i18n, entity, is_partial, &data)?;
        Ok(match points(data.into()) {
            Value::Object(data) => data,
            _ => Document::new(),
        })
    }

    fn invalid(&self, error: Error) -> Result<Value> {
        if !error.is("ValidationError") {
            return Err(error);
        }
        let mut answer = json!({ "slug": self.slug, "errors": errors(&error) });
        if let Some(schema) = self.schema()? {
            answer["schema"] = schema;
        }
        Ok(answer)
    }
}

fn errors(error: &Error) -> Value {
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

async fn read_file(input: &Input, file: Option<&Value>) -> Result<Option<File>> {
    let file = match file {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(path)) => file_at(path)
            .await
            .map_err(|error| Error::internal(format!("{}, open '{path}'", error.message)))?,
        Some(file) => {
            let url = file["url"].as_str().unwrap_or_default();
            let name = file["name"].as_str();
            file_from_url(&input.req, &input.slug, url, name, false).await?
        }
    };
    Ok(Some(file))
}

fn only_id(document: &Document) -> Value {
    json!({ "id": document.id().map(Value::from) })
}

fn failed(result: Value) -> CommandOutput {
    CommandOutput {
        exit_code: 1,
        result: Some(result),
    }
}

async fn create(input: &Input) -> Result<CommandOutput> {
    let validates_drafts = match &input.entity {
        Some(EntityConfig::Collection(collection)) => collection
            .versions
            .get()
            .and_then(|versions| versions.drafts.get())
            .is_some_and(|drafts| drafts.validate),
        _ => true,
    };
    let is_partial = input.flag("draft") && !validates_drafts;
    let is_returning = input.flag("returning");
    let documents = input.args.get("documents").and_then(Value::as_array);
    let (mut docs, mut failures, mut is_invalid) = (Vec::new(), Vec::new(), false);
    for (index, document) in documents.into_iter().flatten().enumerate() {
        let create = async {
            let data = input.data(&document["data"], is_partial)?;
            let file = read_file(input, document.get("file")).await?;
            let args = [("data", data.into()), ("select", input.returned())];
            let mut args: Create = serde_json::from_value(input.operation(args))?;
            args.file = file;
            input.cms.create(args).await
        };
        match create.await {
            Ok(doc) if is_returning => docs.push(json!({ "doc": doc, "index": index })),
            Ok(doc) => docs.push(json!({ "id": doc.id().map(Value::from), "index": index })),
            Err(error) => {
                let mut failure = json!({ "index": index });
                if error.is("ValidationError") {
                    is_invalid = true;
                    failure["issues"] = errors(&error);
                }
                failure["message"] = error.message.as_str().into();
                failures.push(failure);
            }
        }
    }
    let exit_code = u8::from(!failures.is_empty());
    let mut result = json!({ "docs": docs, "errors": failures });
    if is_invalid && let Some(schema) = input.schema()? {
        result["slug"] = input.slug.as_str().into();
        result["schema"] = schema;
    }
    Ok(CommandOutput {
        exit_code,
        result: Some(result),
    })
}

async fn update(input: &Input) -> Result<CommandOutput> {
    let is_returning = input.flag("returning");
    let data = input.data(input.args.get("data").unwrap_or(&Value::Null), true)?;
    let file = read_file(input, input.args.get("file")).await?;
    let args = input.operation([("data", data.into()), ("select", input.returned())]);
    if input.id().is_some() {
        let mut args: UpdateById = serde_json::from_value(args)?;
        args.file = file;
        let doc = input.cms.update_by_id(args).await?;
        let doc = if is_returning {
            doc.into()
        } else {
            only_id(&doc)
        };
        return Ok(CommandOutput::from(doc));
    }
    let mut args: Update = serde_json::from_value(args)?;
    args.file = file;
    let updated = input.cms.update(args).await?;
    let mut result = serde_json::to_value(&updated)?;
    if !updated.errors.is_empty() {
        if let Some(schema) = input.schema()? {
            result["slug"] = input.slug.as_str().into();
            result["schema"] = schema;
        }
        return Ok(failed(result));
    }
    if !is_returning {
        result["docs"] = updated.docs.iter().map(only_id).collect();
    }
    Ok(CommandOutput::from(result))
}

async fn duplicate(input: &Input) -> Result<Value> {
    let data = match input.args.get("data") {
        Some(data) => input.data(data, true)?.into(),
        None => Value::Null,
    };
    let args: Duplicate = serde_json::from_value(input.operation([("data", data)]))?;
    Ok(input.cms.duplicate(args).await?.into())
}

async fn update_global(input: &Input) -> Result<Value> {
    let data = input.data(input.args.get("data").unwrap_or(&Value::Null), false)?;
    let args: UpdateGlobal = serde_json::from_value(input.operation([("data", data.into())]))?;
    Ok(input.cms.update_global(args).await?.into())
}

const INSTRUCTIONS: &str = "payload-llm-instructions";
const ADDED: &str = "additionalInstructions";

async fn instructions(input: &Input, entity: &EntityConfig) -> Result<String> {
    let (kind, configured, is_hidden) = match entity {
        EntityConfig::Collection(collection) => (
            "collection",
            &collection.llm_instructions,
            matches!(collection.admin.hidden, Some(Hidden::Always(true))),
        ),
        EntityConfig::Global(global) => (
            "global",
            &global.llm_instructions,
            matches!(global.admin.hidden, Some(Hidden::Always(true))),
        ),
    };
    let configured = configured.clone().unwrap_or_default();
    let is_own = kind == "collection" && input.slug == INSTRUCTIONS;
    let collection = input.cms.config.collection(INSTRUCTIONS);
    let Some(collection) = collection.filter(|_| !is_hidden && !is_own) else {
        return Ok(configured);
    };
    let args = FindById::new(INSTRUCTIONS, format!("{kind}-{}", input.slug))
        .depth(0)
        .disable_errors(true)
        .override_access(true);
    let saved = input.cms.find_by_id(args).await?;
    let is_added = |field: &&FlattenedField| field.name.as_deref() == Some(ADDED);
    let field = collection.flattened_fields.iter().find(is_added);
    let editor = field.and_then(|field| match &field.kind {
        FieldKind::RichText(kind) => kind.editor.as_ref(),
        _ => None,
    });
    let added = match (saved.as_ref().and_then(|saved| saved.get(ADDED)), editor) {
        (Some(Value::String(text)), _) => text.clone(),
        (Some(value), Some(editor)) if !value.is_null() => editor.write_markdown(value)?,
        _ => String::new(),
    };
    let mut parts = vec![configured, added];
    parts.retain(|part| !part.is_empty());
    Ok(parts.join("\n\n"))
}

async fn describe(input: &Input, kind: &str) -> Result<Value> {
    let (Some(entity), Some(schema)) = (&input.entity, input.schema()?) else {
        return Err(Error::internal(format!(
            "{kind} \"{}\" not found.",
            input.slug
        )));
    };
    let mut answer = json!({ "slug": input.slug, "schema": schema });
    if let EntityConfig::Collection(collection) = entity {
        answer["upload"] = match collection.upload.get() {
            None => json!({ "enabled": false }),
            Some(upload) => {
                let mime_types = &upload.mime_types;
                let mut answer = json!({
                    "enabled": true,
                    "filesRequiredOnCreate": upload.files_required_on_create,
                    "mimeTypes": match mime_types.is_empty() {
                        true => json!(["*/*"]),
                        false => json!(mime_types),
                    },
                });
                if let Some(size) = input.cms.config.upload.limits.get("fileSize") {
                    answer["maxFileSize"] = size.clone();
                }
                answer
            }
        };
    }
    let instructions = instructions(input, entity).await?;
    if !instructions.is_empty() {
        answer["instructions"] = instructions.into();
    }
    Ok(answer)
}

pub(crate) async fn call(name: &str, args: &CommandArgs) -> Result<CommandOutput> {
    if name == "getConfigInfo" {
        let config = args.cms().await?.config.clone();
        let collections: Vec<_> = config
            .collections
            .iter()
            .map(|entity| &entity.slug)
            .collect();
        let globals: Vec<_> = config.globals.iter().map(|entity| &entity.slug).collect();
        return Ok(CommandOutput::from(
            json!({ "collections": collections, "globals": globals }),
        ));
    }
    let input = &Input::new(args, name).await?;
    let cms = &input.cms;
    let has_id = input.id().is_some();
    macro_rules! call {
        ($method:ident $args:ident) => {{
            let args: $args = serde_json::from_value(input.operation([]))?;
            serde_json::to_value(cms.$method(args).await?).map_err(Error::from)
        }};
    }
    let result = match name {
        "countDocuments" => call!(count Count),
        "countGlobalVersions" => call!(count_global_versions CountGlobalVersions),
        "countVersions" => call!(count_versions CountVersions),
        "deleteDocuments" if has_id => call!(delete_by_id DeleteById),
        "deleteDocuments" => call!(delete Delete),
        "findDistinct" => call!(find_distinct FindDistinct),
        "findDocuments" if has_id => call!(find_by_id FindById),
        "findDocuments" => call!(find Find),
        "findGlobal" => call!(find_global FindGlobal),
        "findGlobalVersionByID" => call!(find_global_version_by_id FindGlobalVersionById),
        "findGlobalVersions" => call!(find_global_versions FindGlobalVersions),
        "findVersionByID" => call!(find_version_by_id FindVersionById),
        "findVersions" => call!(find_versions FindVersions),
        "restoreGlobalVersion" => call!(restore_global_version RestoreGlobalVersion),
        "restoreVersion" => call!(restore_version RestoreVersion),
        "getCollectionSchema" => describe(input, "Collection").await,
        "getGlobalSchema" => describe(input, "Global").await,
        "createDocuments" => return create(input).await,
        "updateDocument" => match update(input).await {
            Err(error) => return Ok(failed(input.invalid(error)?)),
            output => return output,
        },
        "duplicateDocument" => match duplicate(input).await {
            Err(error) => return Ok(failed(input.invalid(error)?)),
            result => result,
        },
        "updateGlobal" => match update_global(input).await {
            Err(error) => return Ok(failed(input.invalid(error)?)),
            result => result,
        },
        _ => return Err(Error::internal(format!("Unknown command '{name}'."))),
    };
    Ok(CommandOutput::from(result?))
}
