use std::sync::LazyLock;

use cargohold_contracts::{
    Document, Endpoint, Error, FindGlobal, FindGlobalVersionById, FindGlobalVersions,
    GlobalPermission, Req, Response, RestoreGlobalVersion, Result, UpdateGlobal, ValidateGlobal,
    Value, document, json, json_response,
};
use http::StatusCode;

use crate::{
    collection::{body, update_message, validation_data},
    params::{parse_locales, pick},
    temp_files::without_temp_files,
};

pub(crate) static ENDPOINTS: LazyLock<Vec<Endpoint>> = LazyLock::new(|| {
    vec![
        Endpoint::post("/access", access),
        Endpoint::post("/validate", |req: Req| {
            without_temp_files(req.clone(), validate(req))
        }),
        Endpoint::get("/", find),
        Endpoint::get("/versions/:id", find_version_by_id),
        Endpoint::get("/versions", find_versions),
        Endpoint::post("/versions/:id", restore_version),
        Endpoint::post("/", update),
    ]
});

fn slug(req: &Req) -> Result<&str> {
    let slug = req.route_params.get("global").and_then(Value::as_str);
    let slug =
        slug.ok_or_else(|| Error::api("No global was specified", StatusCode::BAD_REQUEST))?;
    match req.cms.config.global(slug) {
        Some(_) => Ok(slug),
        None => Err(Error::api(
            format!("Global with the slug {slug} was not found"),
            StatusCode::NOT_FOUND,
        )),
    }
}

fn target(req: &Req) -> Result<Document> {
    Ok(document! { "slug": slug(req)? })
}

fn target_with_id(req: &Req) -> Result<Document> {
    Ok(document! { "slug": slug(req)?, "id": req.route_params.get("id") })
}

async fn access(req: Req) -> Result<Response> {
    let args = GlobalPermission {
        data: req.data.is_some().then(|| body(&req)),
        ..GlobalPermission::new(slug(&req)?)
    };
    let auth = &req.cms.operations.auth;
    let permissions = auth.global_permissions(req.clone(), args).await?;
    json_response(StatusCode::OK, &permissions)
}

async fn validate(req: Req) -> Result<Response> {
    let mut args = target(&req)?;
    args.insert("draft".into(), true.into());
    if req.data.is_some() {
        args.insert("data".into(), validation_data(&req)?.into());
    }
    if let Some(locales) = parse_locales(&req.query)? {
        args.insert("locale".into(), locales);
    }
    let args: ValidateGlobal = serde_json::from_value(args.into())?;
    let globals = &req.cms.operations.globals;
    let result = globals.validate_global(req.clone(), args).await?;
    json_response(StatusCode::OK, &result)
}

async fn find(req: Req) -> Result<Response> {
    let names = [
        "data",
        "depth",
        "draft",
        "flattenLocales",
        "populate",
        "select",
    ];
    let mut query = Document::clone(&req.query);
    query.extend(body(&req));
    let args: FindGlobal = pick(&query, &names, target(&req)?)?;
    let globals = &req.cms.operations.globals;
    let doc = globals.find_global(req.clone(), args).await?;
    json_response(StatusCode::OK, &doc)
}

async fn find_version_by_id(req: Req) -> Result<Response> {
    let names = ["depth", "populate", "select"];
    let args: FindGlobalVersionById = pick(&req.query, &names, target_with_id(&req)?)?;
    let globals = &req.cms.operations.globals;
    let version = globals.find_global_version_by_id(req.clone(), args).await?;
    json_response(StatusCode::OK, &version)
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
        "where",
    ];
    let args: FindGlobalVersions = pick(&req.query, &names, target(&req)?)?;
    let globals = &req.cms.operations.globals;
    let page = globals.find_global_versions(req.clone(), args).await?;
    json_response(StatusCode::OK, &page)
}

async fn restore_version(req: Req) -> Result<Response> {
    let names = ["depth", "draft", "populate"];
    let args: RestoreGlobalVersion = pick(&req.query, &names, target_with_id(&req)?)?;
    let globals = &req.cms.operations.globals;
    let doc = globals.restore_global_version(req.clone(), args).await?;
    let message = req.t("version:restoredSuccessfully");
    json_response(StatusCode::OK, &json!({ "doc": doc, "message": message }))
}

async fn update(req: Req) -> Result<Response> {
    let names = [
        "autosave",
        "depth",
        "draft",
        "populate",
        "publishAllLocales",
        "select",
        "unpublishAllLocales",
    ];
    let args: UpdateGlobal = pick(&req.query, &names, target(&req)?)?;
    let args = UpdateGlobal {
        data: body(&req),
        publish_all_locales: Some(args.publish_all_locales == Some(true)),
        ..args
    };
    let globals = &req.cms.operations.globals;
    let result = globals.update_global(req.clone(), args).await?;
    let message = update_message(&req);
    json_response(
        StatusCode::OK,
        &json!({ "message": message, "result": result }),
    )
}
