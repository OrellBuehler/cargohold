use cargohold_contracts::{
    BulkResult, Count, CountGlobalVersions, CountVersions, Delete, DeleteById, Document, Error,
    Find, FindById, FindDistinct, FindGlobal, FindGlobalVersionById, FindGlobalVersions,
    FindVersionById, FindVersions, RestoreGlobalVersion, RestoreVersion, Result, Value,
};
use cargohold_js::{Js, stringify};
use cargohold_local_api::LocalApi;

use super::{Call, ToolResponse, document, failed, json_block};

macro_rules! run {
    ($call:ident $method:ident $args:ident) => {{
        let run = async {
            let args: $args = $call.args([])?;
            let req = &$call.data.req;
            document(req.cms.$method(args.req(req)).await?)
        };
        run.await
    }};
}

fn answer(text: &str, doc: Document) -> ToolResponse {
    let doc = Value::from(doc);
    let answer = ToolResponse::text(format!("{text}\n{}", json_block(&doc)));
    match doc {
        Value::Object(doc) => answer.doc(doc),
        _ => answer,
    }
}

pub(super) async fn run(name: &str, call: &Call) -> Result<ToolResponse> {
    let slug = &call.data.slug;
    let id = call.input("id").to_text();
    let field = call.input("field").to_text();
    let of_collection = format!("in collection \"{slug}\"");
    let of_global = format!("for global \"{slug}\"");
    let (result, done, what) = match name {
        "findDocuments" => return Ok(find(call).await),
        "deleteDocuments" => return Ok(delete(call).await),
        "countDocuments" => (
            run!(call count Count),
            format!("Collection \"{slug}\" contains {{total}} matching documents."),
            format!("counting documents {of_collection}"),
        ),
        "countVersions" => (
            run!(call count_versions CountVersions),
            format!("Collection \"{slug}\" contains {{total}} matching versions."),
            format!("counting versions {of_collection}"),
        ),
        "countGlobalVersions" => (
            run!(call count_global_versions CountGlobalVersions),
            format!("Global \"{slug}\" contains {{total}} matching versions."),
            format!("counting versions {of_global}"),
        ),
        "findDistinct" => (
            run!(call find_distinct FindDistinct),
            format!("Distinct values for \"{field}\" {of_collection}:"),
            format!("finding distinct values {of_collection}"),
        ),
        "findVersionByID" => (
            run!(call find_version_by_id FindVersionById),
            format!("Version \"{id}\" from collection \"{slug}\":"),
            format!("finding version \"{id}\" {of_collection}"),
        ),
        "findVersions" => (
            run!(call find_versions FindVersions),
            format!("Versions for collection \"{slug}\":"),
            format!("finding versions {of_collection}"),
        ),
        "restoreVersion" => (
            run!(call restore_version RestoreVersion),
            format!("Version \"{id}\" restored successfully {of_collection}!\nRestored document:"),
            format!("restoring version \"{id}\" {of_collection}"),
        ),
        "findGlobal" => {
            let result = run!(call find_global FindGlobal);
            return Ok(match result {
                Ok(doc) => answer(&format!("Global \"{slug}\":"), doc),
                Err(error) => failed(&format!("reading global \"{slug}\""), &error),
            });
        }
        "findGlobalVersionByID" => (
            run!(call find_global_version_by_id FindGlobalVersionById),
            format!("Version \"{id}\" from global \"{slug}\":"),
            format!("finding version \"{id}\" {of_global}"),
        ),
        "findGlobalVersions" => (
            run!(call find_global_versions FindGlobalVersions),
            format!("Versions for global \"{slug}\":"),
            format!("finding versions {of_global}"),
        ),
        "restoreGlobalVersion" => (
            run!(call restore_global_version RestoreGlobalVersion).map(|mut result| {
                match result.get_mut("version").map(Value::take) {
                    Some(Value::Object(version)) => version,
                    _ => result,
                }
            }),
            format!("Version \"{id}\" restored successfully {of_global}!\nRestored global:"),
            format!("restoring version \"{id}\" {of_global}"),
        ),
        _ => return Err(Error::internal(format!("Unknown tool '{name}'."))),
    };
    Ok(match result {
        Ok(doc) => {
            let total = doc.get("totalDocs").unwrap_or(&Value::Null).to_text();
            answer(&done.replace("{total}", &total), doc)
        }
        Err(error) => failed(&what, &error).is_error(true),
    })
}

async fn find(call: &Call) -> ToolResponse {
    let slug = &call.data.slug;
    if let Some(id) = call.data.args.get("id").filter(|id| !id.is_null()) {
        return match run!(call find_by_id FindById) {
            Ok(doc) if !doc.is_empty() => {
                let text = stringify(Value::from(doc.clone()));
                ToolResponse::text(format!("Document from collection \"{slug}\":\n{text}")).doc(doc)
            }
            _ => {
                let id = id.to_text();
                tracing::warn!(
                    "[plugin-mcp] Document not found with ID: {id} in collection: {slug}"
                );
                ToolResponse::text(format!(
                    "Error: Document with ID \"{id}\" not found in collection \"{slug}\""
                ))
            }
        };
    }
    let page = match run!(call find Find) {
        Ok(page) => page,
        Err(error) => {
            let what = format!("reading documents from collection \"{slug}\"");
            return failed(&what, &error);
        }
    };
    let number = |name: &str| page.get(name).unwrap_or(&Value::Null).to_text();
    let mut text = format!(
        "Collection: \"{slug}\"\nTotal: {} documents\nPage: {} of {}\n",
        number("totalDocs"),
        number("page"),
        number("totalPages")
    );
    for doc in page
        .get("docs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        text += &format!("\n{}", json_block(doc));
    }
    ToolResponse::text(text).doc(page)
}

async fn delete(call: &Call) -> ToolResponse {
    let slug = &call.data.slug;
    let done = format!("Document deleted successfully from collection \"{slug}\"!");
    let failed = |error: Error| {
        let message = format!(
            "Error deleting document from collection \"{slug}\": {}",
            error.message
        );
        tracing::error!("[plugin-mcp] {message}");
        ToolResponse::error(message)
    };
    if call.data.id().is_some() {
        return match run!(call delete_by_id DeleteById) {
            Ok(doc) => answer(&format!("{done}\nDeleted document:"), doc),
            Err(error) => failed(error),
        };
    }
    let delete = async {
        let args: Delete = call.args([])?;
        let req = &call.data.req;
        req.cms.delete(args.req(req)).await
    };
    let deleted = match delete.await {
        Ok(deleted) => deleted,
        Err(error) => return failed(error),
    };
    let has_errors = !deleted.errors.is_empty();
    match bulk_answer(deleted, &done, "Deleted") {
        Ok(response) if has_errors => response.is_error(true),
        Ok(response) => response,
        Err(error) => failed(error),
    }
}

pub(super) fn bulk_answer(result: BulkResult, done: &str, verb: &str) -> Result<ToolResponse> {
    let mut text = format!(
        "{done}\n{verb}: {} documents\nErrors: {}\n---",
        result.docs.len(),
        result.errors.len()
    );
    let result = document(result)?;
    for (name, label) in [
        ("docs", format!("{verb} documents")),
        ("errors", "Errors".into()),
    ] {
        let list = result.get(name).unwrap_or(&Value::Null);
        if list.as_array().is_some_and(|list| !list.is_empty()) {
            text += &format!("\n\n{label}:\n{}", json_block(list));
        }
    }
    Ok(ToolResponse::text(text).doc(result))
}
