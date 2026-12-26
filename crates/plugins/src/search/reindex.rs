use cargohold_contracts::{
    Count, Delete, Find, Locale, Operation, Permission, Permitted, Req, RequestOptions, Response,
    Result, Select, Value, Where, document, field, json, json_response,
};
use cargohold_js::{Js, Prop, read_json};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{Search, sync::Sync};

#[derive(Default)]
struct Counts {
    docs: i64,
    docs_with_drafts: i64,
    errors: i64,
}

pub(super) async fn reindex(search: &Search, req: Req) -> Result<Response> {
    let answer = |status, message: String| json_response(status, &json!({ "message": message }));
    let data = read_json(&req).await?;
    if !is_allowed(search, &req).await? {
        let message = req.t("error:notAllowedToPerformAction");
        return answer(StatusCode::UNAUTHORIZED, message);
    }
    let names = data.prop("collections").and_then(Value::as_array);
    let names: Vec<String> = names.into_iter().flatten().map(Js::to_text).collect();
    let known = &search.options.collections;
    if names.is_empty() || !names.iter().all(|name| known.contains(name)) {
        let args = document! { "args": "'collections'" };
        let message = req.t_with("error:invalidRequestArgs", &args);
        return answer(StatusCode::BAD_REQUEST, message);
    }

    let total = req
        .transaction(|req| async move {
            let mut total = Counts::default();
            for collection in &names {
                if let Err(error) = reindex_collection(search, &req, collection, &mut total).await {
                    let args = document! { "collection": collection };
                    let message = req.t_with("error:unableToReindexCollection", &args);
                    tracing::error!("{message} {error}");
                }
            }
            Ok((total, names.join(", ")))
        })
        .await;
    let (total, names) = total?;
    let args = document! {
        "collections": names,
        "count": total.docs - total.errors,
        "skips": total.docs_with_drafts - total.docs,
        "total": total.docs_with_drafts,
    };
    let message = req.t_with("general:successfullyReindexed", &args);
    answer(StatusCode::OK, message)
}

async fn is_allowed(search: &Search, req: &Req) -> Result<bool> {
    let permissions = req.cms.permissions(Permission::new().req(req)).await?;
    let Some(own) = permissions.collections.get(&search.slug) else {
        return Ok(false);
    };
    let is_permitted = |permitted: &Permitted| *permitted != Permitted::No;
    Ok(is_permitted(&own.delete)
        && is_permitted(&own.update)
        && (!search.checks_create || is_permitted(&own.create))
        && (!search.checks_read || is_permitted(&own.read)))
}

async fn reindex_collection(
    search: &Search,
    req: &Req,
    collection: &str,
    total: &mut Counts,
) -> Result<()> {
    let old = Delete::new(search.slug.as_str())
        .depth(0)
        .filter(field("doc.relationTo").equals(collection))
        .req(req)
        .select(Select::include(["id"]));
    req.cms.delete(old).await?;

    let versions = req.cms.collection(collection)?.versions.get();
    let has_drafts = versions.is_some_and(|versions| versions.drafts.is_enabled());
    let wants_all = search.options.sync_drafts || !has_drafts;
    let filter = match wants_all {
        true => Where::default(),
        false => field("_status").equals("published"),
    };
    let localization = req.cms.config.localization.as_ref();
    let locale = localization.map(|one| Locale::from(one.default_locale.as_str()));
    let options = RequestOptions {
        locale: locale.or_else(|| req.locale.clone()),
        req: Some(req.clone()),
        ..RequestOptions::default()
    };
    let count = async |filter| {
        let count = Count::new(collection)
            .filter(filter)
            .request(options.clone());
        req.cms.count(count).await.map(|count| count.total_docs)
    };
    let docs_with_drafts = count(Where::default()).await?;
    let docs = match wants_all {
        true => docs_with_drafts,
        false => count(filter.clone()).await?,
    };

    let locales = match localization {
        Some(one) => one
            .locales
            .iter()
            .map(|locale| Some(Locale::Code(locale.code.clone())))
            .collect(),
        None => vec![None],
    };
    let limit = search.options.reindex_batch_size.unwrap_or(50).max(1);
    let mut errors = 0;
    for page in 1..=(docs + limit - 1) / limit {
        let find = Find::new(collection)
            .depth(0)
            .filter(filter.clone())
            .limit(limit)
            .page(page)
            .request(options.clone());
        for doc in req.cms.find(find).await?.docs {
            let mut operation = Operation::Create;
            for locale in &locales {
                let sync = Sync {
                    search,
                    req,
                    collection,
                    doc: &doc,
                    locale: locale.clone().or_else(|| req.locale.clone()),
                };
                if sync.is_skipped().await {
                    continue;
                }
                if !sync.run(operation).await? {
                    errors += 1;
                }
                operation = Operation::Update;
            }
        }
    }
    total.docs += docs;
    total.docs_with_drafts += docs_with_drafts;
    total.errors += errors;
    Ok(())
}
