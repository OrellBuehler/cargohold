use cargohold_app::validation_errors;
use cargohold_contracts::{
    Create, DocumentExt, Duplicate, Error, Id, Result, Update, UpdateById, UpdateGlobal, Value,
    document, json,
};
use cargohold_js::Js;
use cargohold_local_api::LocalApi;

use super::{Call, ToolResponse, document, json_block, read::bulk_answer, upload::read_file};

const SCHEMA: &str = "\n\nUse this schema for data:\n";

struct Failure {
    errors: Value,
    message: String,
    schema: Option<Value>,
}

impl Failure {
    fn new(call: &Call, error: &Error) -> Result<Self> {
        let is_checked = error.is("ValidationError");
        let message = &error.message;
        if !is_checked && !message.contains("validation failed") {
            return Ok(Self {
                errors: Value::Null,
                message: message.clone(),
                schema: None,
            });
        }
        let errors = match is_checked {
            true => validation_errors(error),
            false => json!([{ "message": message }]),
        };
        let messages = errors.as_array().into_iter().flatten().map(|issue| {
            let message = issue["message"].to_text();
            match issue.get("path") {
                Some(path) => format!("{}: {message}", path.to_text()),
                None => message,
            }
        });
        let message = messages.collect::<Vec<_>>().join("\n");
        Ok(Self {
            errors,
            message,
            schema: call.data.schema()?,
        })
    }
}

fn failed(call: &Call, action: &str, target: &str, error: &Error) -> Result<ToolResponse> {
    let slug = &call.data.slug;
    let Failure {
        errors,
        message,
        schema,
    } = Failure::new(call, error)?;
    let mut text = format!("Error {action} {target} \"{slug}\": {message}");
    tracing::error!("[plugin-mcp] {text}");
    let Some(schema) = schema else {
        return Ok(ToolResponse::error(text));
    };
    text += SCHEMA;
    text += &json_block(&schema);
    let details = json!({ "slug": slug, "errors": errors, "schema": schema });
    Ok(ToolResponse::error(text).structured_content(details))
}

const DOCUMENT: &str = "document in collection";

pub(super) async fn create(call: &Call) -> Result<ToolResponse> {
    let is_partial = call.data.flag("draft") && !call.data.validates_drafts();
    let is_returning = call.data.flag("returning");
    let slug = &call.data.slug;
    let req = &call.data.req;
    let documents = call.input("documents").as_array().cloned();
    let documents = documents.unwrap_or_default();
    let (mut docs, mut errors, mut schema) = (Vec::new(), Vec::new(), None);
    for (index, document) in documents.iter().enumerate() {
        let create = async {
            let data = call.data.data(&document["data"], is_partial)?;
            let file = read_file(call, &document["file"]).await?;
            let select = call.data.returned();
            let mut args: Create = call.args([("data", data.into()), ("select", select)])?;
            args.file = file;
            req.cms.create(args.req(req)).await
        };
        match create.await {
            Ok(doc) if is_returning => docs.push(json!({ "doc": doc, "index": index })),
            Ok(doc) => docs.push(json!({ "id": doc.id().map(Value::from), "index": index })),
            Err(error) => {
                let failure = Failure::new(call, &error)?;
                tracing::error!(
                    "[plugin-mcp] Error creating document at index {index} in {slug}: {}",
                    error.message
                );
                let target = format!("Error creating {DOCUMENT} \"{slug}\"");
                let message = format!("{target}: {}", failure.message);
                errors.push(json!({ "index": index, "message": message }));
                schema = schema.or(failure.schema);
            }
        }
    }
    let is_error = docs.is_empty() && !errors.is_empty();
    let retry = match errors.is_empty() {
        true => "",
        false => "\nRetry failed indexes only.",
    };
    let count = docs.len();
    let mut result = document! { "docs": docs, "errors": errors };
    let mut text = format!(
        "Created {count} of {} documents in collection \"{slug}\".{retry}\nResults:\n{}",
        documents.len(),
        json_block(&result.clone().into())
    );
    if let Some(schema) = schema {
        text += SCHEMA;
        text += &json_block(&schema);
        result.insert("schema".into(), schema);
    }
    Ok(ToolResponse::text(text)
        .doc(result.clone())
        .structured_content(result)
        .is_error(is_error))
}

fn only_id(id: Option<Id>) -> Value {
    json!({ "id": id.map(Value::from) })
}

pub(super) async fn update(call: &Call) -> Result<ToolResponse> {
    let update = async {
        let data = call.data.data(call.input("data"), true)?;
        let file = read_file(call, call.input("file")).await?;
        let changes = [("data", data.into()), ("select", call.data.returned())];
        let is_returning = call.data.flag("returning");
        let (req, slug) = (&call.data.req, &call.data.slug);
        if call.data.id().is_some() {
            let mut args: UpdateById = call.args(changes)?;
            args.file = file;
            let doc = req.cms.update_by_id(args.req(req)).await?;
            let doc = match is_returning {
                true => doc,
                false => document(only_id(doc.id()))?,
            };
            let text = format!(
                "Document updated successfully in collection \"{slug}\"!\nResult:\n{}",
                json_block(&doc.clone().into())
            );
            return Ok(ToolResponse::text(text).doc(doc));
        }
        let mut args: Update = call.args(changes)?;
        args.file = file;
        let mut updated = req.cms.update(args.req(req)).await?;
        if !is_returning {
            let docs = updated.docs.iter();
            updated.docs = docs
                .map(|doc| document(only_id(doc.id())))
                .collect::<Result<_>>()?;
        }
        let has_errors = !updated.errors.is_empty();
        let done = format!("Multiple documents updated in collection \"{slug}\"!");
        let mut response = bulk_answer(updated, &done, "Updated")?;
        if !has_errors {
            return Ok(response);
        }
        response.is_error = Some(true);
        if let Some(schema) = call.data.schema()? {
            let doc = response.doc.clone().unwrap_or_default();
            if let Some(Value::String(text)) = response
                .content
                .first_mut()
                .map(|content| &mut content["text"])
            {
                text.push_str(SCHEMA);
                text.push_str(&json_block(&schema));
            }
            let mut details = document! { "slug": slug };
            details.extend(doc);
            details.insert("schema".into(), schema);
            response.structured_content = Some(details.into());
        }
        Ok(response)
    };
    match update.await {
        Ok(response) => Ok(response),
        Err(error) => failed(call, "updating", DOCUMENT, &error),
    }
}

pub(super) async fn duplicate(call: &Call) -> Result<ToolResponse> {
    let duplicate = async {
        let data = match call.input("data") {
            Value::Null => Value::Null,
            data => call.data.data(data, true)?.into(),
        };
        let args: Duplicate = call.args([("data", data)])?;
        let req = &call.data.req;
        req.cms.duplicate(args.req(req)).await
    };
    match duplicate.await {
        Ok(doc) => {
            let text = format!(
                "Document duplicated successfully in collection \"{}\"!\nDuplicated document:\n{}",
                call.data.slug,
                json_block(&doc.clone().into())
            );
            Ok(ToolResponse::text(text).doc(doc))
        }
        Err(error) => failed(call, "duplicating", DOCUMENT, &error),
    }
}

pub(super) async fn update_global(call: &Call) -> Result<ToolResponse> {
    let update = async {
        let data = call.data.data(call.input("data"), false)?;
        let args: UpdateGlobal = call.args([("data", data.into())])?;
        let req = &call.data.req;
        req.cms.update_global(args.req(req)).await
    };
    match update.await {
        Ok(doc) => {
            let text = format!(
                "Global \"{}\" updated successfully!\n{}",
                call.data.slug,
                json_block(&doc.clone().into())
            );
            Ok(ToolResponse::text(text).doc(doc))
        }
        Err(error) => failed(call, "updating", "global", &error),
    }
}
