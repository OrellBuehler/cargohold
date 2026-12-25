use std::sync::{Arc, LazyLock};

use cargohold_contracts::{
    BulkResult, Count, Create, Delete, DeleteById, Document, DocumentPermission, Duplicate,
    Endpoint, Error, Find, FindById, FindVersionById, FindVersions, Id, IdType, RenameFile, Req,
    Response, RestoreVersion, Result, SanitizedCollection, Update, UpdateById, Validate, Value,
    document, json, json_response,
};
use http::StatusCode;

use crate::{
    params::{parse_locales, pick_for_collection as pick},
    temp_files::without_temp_files,
};

pub(crate) const DUPLICATE: &str = "/:id/duplicate";

pub(crate) static ENDPOINTS: LazyLock<Vec<Endpoint>> = LazyLock::new(|| {
    vec![
        Endpoint::get("/count", count),
        Endpoint::post("/", create),
        Endpoint::delete("/", delete),
        Endpoint::delete("/:id", delete_by_id),
        Endpoint::post("/access/:id?", access),
        Endpoint::post("/validate", |req: Req| {
            without_temp_files(req.clone(), validate(req))
        }),
        Endpoint::post("/:id/validate", |req: Req| {
            without_temp_files(req.clone(), validate_by_id(req))
        }),
        Endpoint::get("/versions", find_versions),
        Endpoint::post(DUPLICATE, duplicate),
        Endpoint::get("/", find),
        Endpoint::get("/:id", find_by_id),
        Endpoint::get("/versions/:id", find_version_by_id),
        Endpoint::post("/versions/:id", restore_version),
        Endpoint::post("/:id/rename", rename_file),
        Endpoint::patch("/", update),
        Endpoint::patch("/:id", update_by_id),
    ]
});

fn collection(req: &Req) -> Result<&Arc<SanitizedCollection>> {
    let slug = req.route_params.get("collection").and_then(Value::as_str);
    let slug =
        slug.ok_or_else(|| Error::api("No collection was specified", StatusCode::BAD_REQUEST))?;
    req.cms.config.collection(slug).ok_or_else(|| {
        Error::api(
            format!("Collection with the slug {slug} was not found"),
            StatusCode::NOT_FOUND,
        )
    })
}

fn target(req: &Req) -> Result<Document> {
    Ok(document! { "collection": collection(req)?.slug })
}

fn target_with_id(req: &Req) -> Result<Document> {
    let id = id(req)?.ok_or_else(|| Error::api("ID was not specified", StatusCode::BAD_REQUEST))?;
    Ok(document! { "collection": collection(req)?.slug, "id": id })
}

fn id(req: &Req) -> Result<Option<Id>> {
    let Some(id) = req.route_params.get("id").and_then(Value::as_str) else {
        return Ok(None);
    };
    let id_type = collection(req)?.custom_id_type;
    if req.cms.db.default_id_type() == IdType::Text || id_type == Some(IdType::Text) {
        return Ok(Some(id.into()));
    }
    Ok(Some(leading_number(id)))
}

fn leading_number(text: &str) -> Id {
    let text = text.trim_start();
    let digits = text.trim_start_matches(['+', '-']);
    let sign = text.len() - digits.len();
    let whole = digits
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(digits.len());
    let fraction = digits[whole..]
        .strip_prefix('.')
        .map(|rest| rest.bytes().take_while(u8::is_ascii_digit).count())
        .filter(|length| *length > 0);
    let end = sign + whole + fraction.map_or(0, |length| length + 1);
    let number = &text[..end];
    number.parse::<i64>().map_or_else(
        |_| if number.is_empty() { "NaN" } else { number }.into(),
        Id::Number,
    )
}

pub(crate) fn body(req: &Req) -> Document {
    match req.data.as_deref() {
        Some(Value::Object(data)) => data.clone(),
        _ => Document::new(),
    }
}

pub(crate) fn validation_data(req: &Req) -> Result<Document> {
    match req.data.as_deref() {
        Some(Value::Object(data)) => Ok(data.clone()),
        _ => Err(Error::api(
            "Validation data must be an object.",
            StatusCode::BAD_REQUEST,
        )),
    }
}

pub(crate) fn update_message(req: &Req) -> String {
    let is_set = |name| req.query.get(name).and_then(Value::as_str) == Some("true");
    req.t(if is_set("autosave") {
        "version:autosavedSuccessfully"
    } else if is_set("draft") {
        "version:draftSavedSuccessfully"
    } else {
        "general:updatedSuccessfully"
    })
}

fn label(req: &Req, is_one: bool) -> Result<Option<String>> {
    let labels = collection(req)?.labels.as_ref();
    let label = labels.map(|labels| {
        if is_one {
            &labels.singular
        } else {
            &labels.plural
        }
    });
    Ok(label.and_then(|label| label.resolve(&req.i18n)))
}

async fn count(req: Req) -> Result<Response> {
    let args: Count = pick(&req.query, &["trash", "where"], target(&req)?)?;
    let total = req.cms.operations.read.count(req.clone(), args).await?;
    json_response(StatusCode::OK, &total)
}

async fn create(req: Req) -> Result<Response> {
    let names = [
        "autosave",
        "depth",
        "draft",
        "populate",
        "publishAllLocales",
        "select",
    ];
    let args = Create {
        data: body(&req),
        file: req.file.as_deref().cloned(),
        ..pick(&req.query, &names, target(&req)?)?
    };
    let doc = req.cms.operations.write.create(req.clone(), args).await?;
    let label = label(&req, true)?;
    let message = req.t_with("general:successfullyCreated", &document! { "label": label });
    json_response(
        StatusCode::CREATED,
        &json!({ "doc": doc, "message": message }),
    )
}

async fn delete(req: Req) -> Result<Response> {
    let mut fixed = target(&req)?;
    keep_lock(&req, &mut fixed);
    let names = ["depth", "populate", "select", "trash", "where"];
    let args: Delete = pick(&req.query, &names, fixed)?;
    let result = req.cms.operations.write.delete(req.clone(), args).await?;
    bulk_response(
        &req,
        result,
        "general:deletedCountSuccessfully",
        "error:unableToDeleteCount",
    )
}

async fn delete_by_id(req: Req) -> Result<Response> {
    let mut fixed = target_with_id(&req)?;
    keep_lock(&req, &mut fixed);
    let names = ["depth", "populate", "select", "trash"];
    let args: DeleteById = pick(&req.query, &names, fixed)?;
    let write = &req.cms.operations.write;
    let doc = write.delete_by_id(req.clone(), args).await?;
    let message = req.t("general:deletedSuccessfully");
    json_response(StatusCode::OK, &json!({ "doc": doc, "message": message }))
}

fn keep_lock(req: &Req, args: &mut Document) {
    let overrides = req.query.get("overrideLock").and_then(Value::as_str) == Some("true");
    args.insert("overrideLock".into(), overrides.into());
}

fn bulk_response(req: &Req, result: BulkResult, success: &str, failure: &str) -> Result<Response> {
    let BulkResult { docs, mut errors } = result;
    if errors.is_empty() {
        let vars = document! { "count": docs.len(), "label": label(req, docs.len() == 1)? };
        let message = req.t_with(success, &vars);
        return json_response(
            StatusCode::OK,
            &json!({ "docs": docs, "errors": errors, "message": message }),
        );
    }
    for error in errors.iter_mut().filter(|error| !error.is_public) {
        error.message = "Something went wrong.".into();
    }
    let total = docs.len() + errors.len();
    let vars = document! {
        "count": errors.len(),
        "label": label(req, total == 1)?,
        "total": total,
    };
    let message = req.t_with(failure, &vars);
    json_response(
        StatusCode::BAD_REQUEST,
        &json!({ "docs": docs, "errors": errors, "message": message }),
    )
}

async fn access(req: Req) -> Result<Response> {
    let args = DocumentPermission {
        id: id(&req)?,
        data: req.data.is_some().then(|| body(&req)),
        ..DocumentPermission::new(collection(&req)?.slug.as_str())
    };
    let auth = &req.cms.operations.auth;
    let permissions = auth.document_permissions(req.clone(), args).await?;
    json_response(StatusCode::OK, &permissions)
}

async fn validate(req: Req) -> Result<Response> {
    let mut fixed = target(&req)?;
    fixed.insert("data".into(), validation_data(&req)?.into());
    run_validation(req, fixed).await
}

async fn validate_by_id(req: Req) -> Result<Response> {
    let mut fixed = target_with_id(&req)?;
    fixed.insert("draft".into(), true.into());
    if req.data.is_some() {
        fixed.insert("data".into(), validation_data(&req)?.into());
    }
    run_validation(req, fixed).await
}

async fn run_validation(req: Req, mut args: Document) -> Result<Response> {
    if let Some(locales) = parse_locales(&req.query)? {
        args.insert("locale".into(), locales);
    }
    let args: Validate = serde_json::from_value(args.into())?;
    let result = req.cms.operations.write.validate(req.clone(), args).await?;
    json_response(StatusCode::OK, &result)
}

async fn find_versions(req: Req) -> Result<Response> {
    let names = [
        "depth",
        "limit",
        "page",
        "pagination",
        "populate",
        "select",
        "sort",
        "trash",
        "where",
    ];
    let args: FindVersions = pick(&req.query, &names, target(&req)?)?;
    let versions = &req.cms.operations.versions;
    let page = versions.find_versions(req.clone(), args).await?;
    json_response(StatusCode::OK, &page)
}

async fn duplicate(req: Req) -> Result<Response> {
    let mut fixed = target_with_id(&req)?;
    if req.query.get("draft").and_then(Value::as_str) != Some("false") {
        fixed.insert("draft".into(), true.into());
    }
    let names = ["depth", "draft", "populate", "select", "selectedLocales"];
    let args = Duplicate {
        data: body(&req),
        ..pick(&req.query, &names, fixed)?
    };
    let write = &req.cms.operations.write;
    let doc = write.duplicate(req.clone(), args).await?;
    let label = label(&req, true)?;
    let message = req.t_with(
        "general:successfullyDuplicated",
        &document! { "label": label },
    );
    json_response(StatusCode::OK, &json!({ "doc": doc, "message": message }))
}

async fn find(req: Req) -> Result<Response> {
    let names = [
        "depth",
        "draft",
        "joins",
        "limit",
        "page",
        "pagination",
        "populate",
        "select",
        "sort",
        "trash",
        "where",
    ];
    let args: Find = pick(&req.query, &names, target(&req)?)?;
    let page = req.cms.operations.read.find(req.clone(), args).await?;
    json_response(StatusCode::OK, &page)
}

async fn find_by_id(req: Req) -> Result<Response> {
    let names = [
        "data",
        "depth",
        "draft",
        "flattenLocales",
        "joins",
        "populate",
        "select",
        "trash",
    ];
    let mut query = Document::clone(&req.query);
    query.extend(body(&req));
    let args: FindById = pick(&query, &names, target_with_id(&req)?)?;
    let doc = req
        .cms
        .operations
        .read
        .find_by_id(req.clone(), args)
        .await?;
    json_response(StatusCode::OK, &doc)
}

async fn find_version_by_id(req: Req) -> Result<Response> {
    let names = ["depth", "populate", "select", "trash"];
    let args: FindVersionById = pick(&req.query, &names, target_with_id(&req)?)?;
    let versions = &req.cms.operations.versions;
    let version = versions.find_version_by_id(req.clone(), args).await?;
    json_response(StatusCode::OK, &version)
}

async fn restore_version(req: Req) -> Result<Response> {
    let names = ["depth", "draft", "populate"];
    let args: RestoreVersion = pick(&req.query, &names, target_with_id(&req)?)?;
    let versions = &req.cms.operations.versions;
    let mut doc = versions.restore_version(req.clone(), args).await?;
    let message = req.t("version:restoredSuccessfully");
    doc.insert("message".into(), message.into());
    json_response(StatusCode::OK, &doc)
}

async fn rename_file(req: Req) -> Result<Response> {
    let body = body(&req);
    let filename = body.get("filename").and_then(Value::as_str);
    let draft = match body.get("draft") {
        None => Some(false),
        Some(draft) => draft.as_bool(),
    };
    let (Some(filename), Some(draft)) = (filename, draft) else {
        return Err(Error::api(
            "Rename requires a filename and an optional boolean draft.",
            StatusCode::BAD_REQUEST,
        ));
    };
    let mut args = target_with_id(&req)?;
    args.insert("filename".into(), filename.into());
    args.insert("draft".into(), draft.into());
    let args: RenameFile = serde_json::from_value(args.into())?;
    let write = &req.cms.operations.write;
    let doc = write.rename_file(req.clone(), args).await?;
    let message = req.t("general:updatedSuccessfully");
    json_response(StatusCode::OK, &json!({ "doc": doc, "message": message }))
}

async fn update(req: Req) -> Result<Response> {
    let mut fixed = target(&req)?;
    keep_lock(&req, &mut fixed);
    let names = [
        "depth",
        "draft",
        "limit",
        "populate",
        "publishAllLocales",
        "select",
        "sort",
        "trash",
        "unpublishAllLocales",
        "where",
    ];
    let args = Update {
        data: body(&req),
        file: req.file.as_deref().cloned(),
        ..pick(&req.query, &names, fixed)?
    };
    let result = req.cms.operations.write.update(req.clone(), args).await?;
    bulk_response(
        &req,
        result,
        "general:updatedCountSuccessfully",
        "error:unableToUpdateCount",
    )
}

async fn update_by_id(req: Req) -> Result<Response> {
    let mut fixed = target_with_id(&req)?;
    keep_lock(&req, &mut fixed);
    let names = [
        "autosave",
        "depth",
        "draft",
        "populate",
        "publishAllLocales",
        "select",
        "trash",
        "unpublishAllLocales",
    ];
    let args = UpdateById {
        data: body(&req),
        file: req.file.as_deref().cloned(),
        ..pick(&req.query, &names, fixed)?
    };
    let write = &req.cms.operations.write;
    let doc = write.update_by_id(req.clone(), args).await?;
    let message = update_message(&req);
    json_response(StatusCode::OK, &json!({ "doc": doc, "message": message }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_read_like_parse_float() {
        for (text, expected) in [
            ("12", Id::Number(12)),
            ("12?trash=true#", Id::Number(12)),
            ("-3", Id::Number(-3)),
            ("1.5", "1.5".into()),
            ("1.x", Id::Number(1)),
            ("abc", "NaN".into()),
            ("../users/me", "NaN".into()),
            ("99999999999999999999", "99999999999999999999".into()),
        ] {
            assert_eq!(leading_number(text), expected, "{text}");
        }
    }
}
