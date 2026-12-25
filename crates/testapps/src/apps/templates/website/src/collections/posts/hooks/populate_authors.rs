use cargohold::{
    Document, FindById, LocalApi, ReadHookArgs, Result, Value,
    js::{Append, Assign, Js, Prop, run_async},
    json,
};

pub async fn populate_authors(mut args: ReadHookArgs) -> Result<Option<Document>> {
    if args.doc.prop("authors").is_truthy() && args.doc.prop("authors").length().to_number() > 0.0 {
        let mut author_docs: Option<Value> = Some(json!([]));
        for author in args.doc.prop("authors").list().cloned().unwrap_or_default() {
            if run_async(async {
                let author_doc = args
                    .req
                    .cms
                    .find_by_id(
                        FindById::new(
                            "users",
                            (if author.type_of() == "object" {
                                author.prop("id").cloned()
                            } else {
                                author.to_json()
                            })
                            .to_id(),
                        )
                        .depth(0)
                        .override_access(true),
                    )
                    .await?;
                if author_doc.is_some() {
                    author_docs.append(&author_doc);
                }
                if author_docs.length().to_number() > 0.0 {
                    args.doc.assign(
                        "populatedAuthors",
                        author_docs.list().map(|items| {
                            items
                                .iter()
                                .map(|author_doc_2| {
                                    Some(Value::from(
                                        Document::new()
                                            .with("id", author_doc_2.prop("id"))
                                            .with("name", author_doc_2.prop("name")),
                                    ))
                                })
                                .collect::<Value>()
                        }),
                    );
                }
                Ok(())
            })
            .await
            .is_err()
            {}
        }
    }
    Ok(Some(args.doc))
}
