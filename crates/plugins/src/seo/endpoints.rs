use std::{collections::HashSet, sync::Arc};

use cargohold_auth::can_access_admin;
use cargohold_contracts::{
    AccessArgs, Count, Document, DocumentExt, Endpoint, EntityConfig, Error, FindById, FindGlobal,
    Function, Id, Req, Result, Value, execute_access, field, json,
};
use cargohold_js::{read_json, text_response};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{GenerateArgs, SeoOptions};

type Generate = Function<GenerateArgs, Value>;

pub(super) fn endpoints(
    options: Arc<SeoOptions>,
    collections: HashSet<String>,
) -> impl Iterator<Item = Endpoint> {
    let as_value = |generate: &Option<Function<GenerateArgs, String>>| {
        let generate = generate.clone()?;
        Some(Function::new(move |args: GenerateArgs| generate.call(args)))
    };
    let functions: [(&str, Option<Generate>); 3] = [
        ("title", as_value(&options.generate_title)),
        ("description", as_value(&options.generate_description)),
        ("image", options.generate_image.clone()),
    ];
    let collections = Arc::new(collections);
    functions.into_iter().map(move |(name, generate)| {
        let (collections, options) = (collections.clone(), options.clone());
        let path = format!("/plugin-seo/generate-{name}");
        Endpoint::post(path, move |req: Req| {
            let generate = generate.clone();
            let (collections, options) = (collections.clone(), options.clone());
            async move {
                let args = authorize(&req, &collections, &options.globals).await?;
                let result = match generate {
                    Some(generate) => generate.call(args).await?,
                    None => "".into(),
                };
                text_response(StatusCode::OK, json!({ "result": result }).to_string())
            }
        })
    })
}

async fn authorize(
    req: &Req,
    collections: &HashSet<String>,
    globals: &[String],
) -> Result<GenerateArgs> {
    if req.user.is_none() {
        return Err(Error::unauthorized(&req.i18n));
    }
    can_access_admin(req).await?;
    let forbidden = || Error::forbidden(&req.i18n);
    let Value::Object(data) = read_json(req).await? else {
        return Err(forbidden());
    };
    let slug = |name: &str| data.text(name).filter(|slug| !slug.is_empty());
    let config = &req.cms.config;
    let entity = match (slug("collectionSlug"), slug("globalSlug")) {
        (Some(slug), None) if collections.contains(slug) => {
            let collection = config.collection(slug).ok_or_else(forbidden)?;
            check_document(req, slug, &data).await?;
            EntityConfig::Collection(collection.clone())
        }
        (None, Some(slug)) if globals.iter().any(|global| global == slug) => {
            let global = config.global(slug).ok_or_else(forbidden)?;
            let find = FindGlobal::new(slug)
                .depth(0)
                .disable_errors(true)
                .draft(true)
                .req(req);
            if req.cms.find_global(find).await?.is_none() {
                return Err(forbidden());
            }
            EntityConfig::Global(global.clone())
        }
        _ => return Err(forbidden()),
    };
    Ok(GenerateArgs {
        req: req.clone(),
        doc: doc(&data),
        locale: data.text("locale").map(Into::into),
        entity,
        data,
    })
}

fn doc(data: &Document) -> Document {
    let doc = data.get("doc").and_then(Value::as_object);
    doc.cloned().unwrap_or_default()
}

async fn check_document(req: &Req, slug: &str, data: &Document) -> Result<()> {
    let forbidden = || Error::forbidden(&req.i18n);
    let doc = doc(data);
    let mut ids = Vec::new();
    for id in [data.get("id"), doc.get("id")].into_iter().flatten() {
        if !id.is_null() {
            ids.push(Id::from_value(id).ok_or_else(forbidden)?);
        }
    }
    if let [one, two] = ids.as_slice()
        && one.to_string() != two.to_string()
    {
        return Err(forbidden());
    }
    if let Some(id) = ids.into_iter().next() {
        let find = FindById::new(slug, id.clone())
            .depth(0)
            .disable_errors(true)
            .draft(true)
            .trash(true)
            .req(req);
        if req.cms.find_by_id(find).await?.is_some() {
            return Ok(());
        }
        let count = Count::new(slug)
            .disable_errors(true)
            .override_access(true)
            .trash(true)
            .filter(field("id").equals(id))
            .req(req);
        if req.cms.count(count).await?.total_docs > 0 {
            return Err(forbidden());
        }
    }
    let access = req.cms.collection(slug)?.access.create.clone();
    let args = AccessArgs {
        data: Some(Arc::new(doc)),
        ..AccessArgs::new(req, slug)
    };
    execute_access(access.as_ref(), args, false).await?;
    Ok(())
}
