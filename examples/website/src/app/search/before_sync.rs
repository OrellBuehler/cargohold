use cargohold::{
    Document, FindById, LocalApi, Result, Select, document,
    js::{Assign, Js, Prop, log},
    json,
    plugins::search::BeforeSyncArgs,
};

pub async fn before_sync_with_search(args: BeforeSyncArgs) -> Result<Document> {
    let doc = &args.original_doc;
    let meta = doc.prop("meta");
    let image = meta.prop("image");

    let mut categories = Vec::new();
    for category in doc.prop("categories").list().into_iter().flatten() {
        if !category.is_truthy() {
            continue;
        }
        let category = if category.type_of() == "object" {
            category.to_object()
        } else {
            let find = FindById::new("categories", category.to_id())
                .disable_errors(true)
                .depth(0)
                .select(Select(document! { "title": true }))
                .req(&args.req)
                .override_access(true);
            let Some(category) = args.req.cms.find_by_id(find).await? else {
                log::error(format!(
                    "Failed. Category not found when syncing collection '{}' with id: '{}' to search.",
                    args.search_doc.prop("doc").prop("relationTo").to_text(),
                    doc.prop("id").to_text(),
                ));
                continue;
            };
            category
        };
        categories.push(
            json!({ "relationTo": "categories", "categoryID": category.prop("id").to_text() })
                .with("title", category.prop("title")),
        );
    }

    let meta = meta
        .to_object()
        .with("title", meta.prop("title").truthy_or(doc.prop("title")))
        .with("image", image.prop("id").truthy_or(image))
        .with("description", meta.prop("description"));
    Ok(args
        .search_doc
        .with("slug", doc.prop("slug"))
        .with("meta", meta)
        .with("categories", json!(categories)))
}
