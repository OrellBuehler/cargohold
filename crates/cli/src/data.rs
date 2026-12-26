use cargohold_app::{DataCall, validation_errors};
use cargohold_contracts::{
    CommandArgs, CommandOutput, Count, CountGlobalVersions, CountVersions, Create, Delete,
    DeleteById, Document, DocumentExt, Duplicate, EntityConfig, Error, File, Find, FindById,
    FindDistinct, FindGlobal, FindGlobalVersionById, FindGlobalVersions, FindVersionById,
    FindVersions, RequestOptions, RestoreGlobalVersion, RestoreVersion, Result, Update, UpdateById,
    UpdateGlobal, Value, json,
};
use cargohold_files::{file_at, file_from_url};
use cargohold_local_api::LocalApi;

async fn data_call(args: &CommandArgs, command: &str) -> Result<DataCall> {
    let cms = args.cms().await?;
    let slug = args.args.text("slug").unwrap_or_default();
    let req = cms.request(RequestOptions::default());
    Ok(DataCall::new(req, command, slug, args.args.clone()))
}

fn invalid(input: &DataCall, error: Error) -> Result<Value> {
    if !error.is("ValidationError") {
        return Err(error);
    }
    let mut answer = json!({ "slug": input.slug, "errors": validation_errors(&error) });
    if let Some(schema) = input.schema()? {
        answer["schema"] = schema;
    }
    Ok(answer)
}

async fn read_file(input: &DataCall, file: Option<&Value>) -> Result<Option<File>> {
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

async fn create(input: &DataCall) -> Result<CommandOutput> {
    let is_partial = input.flag("draft") && !input.validates_drafts();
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
            input.req.cms.create(args).await
        };
        match create.await {
            Ok(doc) if is_returning => docs.push(json!({ "doc": doc, "index": index })),
            Ok(doc) => docs.push(json!({ "id": doc.id().map(Value::from), "index": index })),
            Err(error) => {
                let mut failure = json!({ "index": index });
                if error.is("ValidationError") {
                    is_invalid = true;
                    failure["issues"] = validation_errors(&error);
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

async fn update(input: &DataCall) -> Result<CommandOutput> {
    let is_returning = input.flag("returning");
    let data = input.data(input.args.get("data").unwrap_or(&Value::Null), true)?;
    let file = read_file(input, input.args.get("file")).await?;
    let args = input.operation([("data", data.into()), ("select", input.returned())]);
    if input.id().is_some() {
        let mut args: UpdateById = serde_json::from_value(args)?;
        args.file = file;
        let doc = input.req.cms.update_by_id(args).await?;
        let doc = if is_returning {
            doc.into()
        } else {
            only_id(&doc)
        };
        return Ok(CommandOutput::from(doc));
    }
    let mut args: Update = serde_json::from_value(args)?;
    args.file = file;
    let updated = input.req.cms.update(args).await?;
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

async fn duplicate(input: &DataCall) -> Result<Value> {
    let data = match input.args.get("data") {
        Some(data) => input.data(data, true)?.into(),
        None => Value::Null,
    };
    let args: Duplicate = serde_json::from_value(input.operation([("data", data)]))?;
    Ok(input.req.cms.duplicate(args).await?.into())
}

async fn update_global(input: &DataCall) -> Result<Value> {
    let data = input.data(input.args.get("data").unwrap_or(&Value::Null), false)?;
    let args: UpdateGlobal = serde_json::from_value(input.operation([("data", data.into())]))?;
    Ok(input.req.cms.update_global(args).await?.into())
}

async fn describe(input: &DataCall, kind: &str) -> Result<Value> {
    let (Some(entity), Some(schema)) = (&input.entity, input.schema()?) else {
        return Err(Error::internal(format!(
            "{kind} \"{}\" not found.",
            input.slug
        )));
    };
    let mut answer = json!({ "slug": input.slug, "schema": schema });
    if matches!(entity, EntityConfig::Collection(_)) {
        answer["upload"] = input.upload();
    }
    let instructions = input.instructions(true).await;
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
    let input = &data_call(args, name).await?;
    let cms = &input.req.cms;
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
            Err(error) => return Ok(failed(invalid(input, error)?)),
            output => return output,
        },
        "duplicateDocument" => match duplicate(input).await {
            Err(error) => return Ok(failed(invalid(input, error)?)),
            result => result,
        },
        "updateGlobal" => match update_global(input).await {
            Err(error) => return Ok(failed(invalid(input, error)?)),
            result => result,
        },
        _ => return Err(Error::internal(format!("Unknown command '{name}'."))),
    };
    Ok(CommandOutput::from(result?))
}
