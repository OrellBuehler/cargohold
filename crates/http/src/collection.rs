use std::sync::{Arc, LazyLock};

use cargohold_contracts::{
    Create, Document, Endpoint, Error, Find, Req, Response, Result, SanitizedCollection, Value,
    document, json, json_response,
};
use http::StatusCode;

use crate::{params::pick, read_data};

pub(crate) static ENDPOINTS: LazyLock<Vec<Endpoint>> =
    LazyLock::new(|| vec![Endpoint::post("/", create), Endpoint::get("/", find)]);

fn collection(req: &Req) -> Result<&Arc<SanitizedCollection>> {
    let slug = req.route_params.get("collection").and_then(Value::as_str);
    req.cms.collection(slug.unwrap_or_default())
}

async fn create(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection(&req)?.clone();
    let mut args = pick(
        &req.query,
        &[
            "autosave",
            "depth",
            "draft",
            "populate",
            "publishAllLocales",
            "select",
        ],
    )?;
    let data = match req.data.as_deref() {
        Some(Value::Object(data)) => data.clone(),
        _ => Document::new(),
    };
    args.insert("collection".into(), collection.slug.as_str().into());
    let args = Create {
        data,
        ..serde_json::from_value(args.into())?
    };
    let doc = req.cms.operations.write.create(req.clone(), args).await?;
    let label = collection
        .labels
        .as_ref()
        .and_then(|labels| labels.singular.resolve(&req.i18n));
    let message = req.t_with("general:successfullyCreated", &document! { "label": label });
    json_response(
        StatusCode::CREATED,
        &json!({ "doc": doc, "message": message }),
    )
}

async fn find(req: Req) -> Result<Response> {
    let collection = collection(&req)?;
    let mut args = pick(
        &req.query,
        &[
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
        ],
    )?;
    args.insert("collection".into(), collection.slug.as_str().into());
    let args: Find = serde_json::from_value(args.into()).map_err(Error::from)?;
    let page = req.cms.operations.read.find(req.clone(), args).await?;
    json_response(StatusCode::OK, &page)
}
