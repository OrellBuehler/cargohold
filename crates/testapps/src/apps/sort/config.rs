use std::env;

use cargohold::{
    Config, Cors, Create, Delete, Endpoint, LocalApi, Localization, Origins, Req, Response, Result,
    TypescriptConfig, Where, document, js::Js, json, json_response,
};
use http::StatusCode;

use crate::apps::sort::collections::{
    default_sort, drafts, localized, non_unique_sort, orderable, orderable_join, posts,
};

async fn post_seed_handler(req: Req) -> Result<Response> {
    let cms = &req.cms;
    for collection in ["orderable", "orderable-join"] {
        cms.delete(
            Delete::new(collection)
                .filter(Where::default())
                .override_access(true),
        )
        .await?;
    }
    let create =
        |collection: &str, data| cms.create(Create::new(collection, data).override_access(true));
    let join = create("orderable-join", document! { "title": "Join A" }).await?;
    for title in ["A", "B", "C", "D"] {
        let data = document! { "title": title, "orderableField": join.get("id") };
        create("orderable", data).await?;
    }
    create("orderable-join", document! { "title": "Join B" }).await?;
    for i in 0..10 {
        let data = document! {
            "createdAt": format!("2020-01-01T00:00:{i:02}.000Z"),
            "title": format!("Post {i}"),
            "order": if i > 3 { 2 } else { 1 },
        };
        create("non-unique-sort", data).await?;
    }
    json_response(StatusCode::OK, &json!({ "success": true }))
}

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts_collection())
        .collection(drafts::drafts_collection())
        .collection(default_sort::default_sort_collection())
        .collection(non_unique_sort::non_unique_sort_collection())
        .collection(localized::localized_collection())
        .collection(orderable::orderable_collection())
        .collection(orderable_join::orderable_join_collection())
        .cors(Cors {
            origins: Origins::List(vec![
                format!(
                    "http://localhost:{}",
                    env::var("PORT").ok().truthy_or("3000").to_text()
                ),
                "http://localhost:3001".to_string(),
            ]),
            headers: Vec::new(),
        })
        .endpoint(Endpoint::post("/seed", post_seed_handler))
        .localization(Localization::new(vec!["en".into(), "nb".into()], "en"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
