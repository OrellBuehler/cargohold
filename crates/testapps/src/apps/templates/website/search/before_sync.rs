use cargohold::{
    Document, FindById, LocalApi, Result, Select, Value, document,
    js::{Append, Assign, Js, Prop, log},
    json,
    plugins::search::BeforeSyncArgs,
};

pub async fn before_sync_with_search(args: BeforeSyncArgs) -> Result<Option<Document>> {
    let mut modified_doc = args
        .search_doc
        .clone()
        .with("slug", args.original_doc.prop("slug"))
        .with(
            "meta",
            Document::new()
                .with_all(args.original_doc.prop("meta"))
                .with(
                    "title",
                    args.original_doc
                        .prop("meta")
                        .prop("title")
                        .truthy_or(args.original_doc.prop("title")),
                )
                .with(
                    "image",
                    args.original_doc
                        .prop("meta")
                        .prop("image")
                        .prop("id")
                        .truthy_or(args.original_doc.prop("meta").prop("image")),
                )
                .with(
                    "description",
                    args.original_doc.prop("meta").prop("description"),
                ),
        )
        .with("categories", json!([]));
    if args.original_doc.prop("categories").is_truthy()
        && args.original_doc.prop("categories").is_array()
        && args.original_doc.prop("categories").length().to_number() > 0.0
    {
        let mut populated_categories: Option<Value> = Some(json!([]));
        for category in args
            .original_doc
            .prop("categories")
            .list()
            .into_iter()
            .flatten()
        {
            if !category.is_truthy() {
                continue;
            }
            if category.type_of() == "object" {
                populated_categories.append(category);
                continue;
            }
            let doc = args
                .req
                .cms
                .find_by_id(
                    FindById::new("categories", category.to_id())
                        .disable_errors(true)
                        .depth(0)
                        .select(Select(document! { "title": true }))
                        .req(&args.req)
                        .override_access(true),
                )
                .await?;
            if doc.is_some() {
                populated_categories.append(&doc);
            } else {
                log::error(format!(
                    "Failed. Category not found when syncing collection '{}' with \
        id: '{}' to search.",
                    args.search_doc.prop("doc").prop("relationTo").to_text(),
                    args.original_doc.prop("id").to_text()
                ));
            }
        }
        modified_doc.assign(
            "categories",
            populated_categories.list().map(|items| {
                items
                    .iter()
                    .map(|each| {
                        Some(Value::from(
                            Document::new()
                                .with("relationTo", "categories")
                                .with("categoryID", each.prop("id").to_text())
                                .with("title", each.prop("title")),
                        ))
                    })
                    .collect::<Value>()
            }),
        );
    }
    Ok(Some(modified_doc))
}
