use cargohold::{
    BeforeValidateArgs, Document, Error, Find, LocalApi, Result, Value, Where,
    js::{Assign, Js, Prop, field_error, join_lists},
    json,
};

pub async fn unique_slug(args: BeforeValidateArgs) -> Result<Option<Document>> {
    if !args.data.prop("slug").is_truthy() {
        return Ok(Some(args.data));
    }
    let existing = args
        .req
        .cms
        .find(
            Find::new("posts")
                .limit(1)
                .req(&args.req)
                .filter(Where::from(Document::new().with(
                    "and",
                    join_lists([
                        Some(json!([Some(Value::from(Document::new().with(
                            "slug",
                            Document::new().with("equals", args.data.prop("slug").or_null())
                        )))])),
                        (if args.original_doc.prop("id").is_truthy() {
                            Some(json!([Some(Value::from(
                                Document::new().with(
                                    "id",
                                    Document::new()
                                        .with("not_equals", args.original_doc.prop("id").or_null())
                                )
                            ))]))
                        } else {
                            Some(json!([]))
                        }),
                    ]),
                ))),
        )
        .await?;
    if existing.info.total_docs > 0 {
        return Err(Error::validation(
            &args.req.i18n,
            None,
            None,
            vec![field_error(
                "slug",
                format!(
                    "Another post has the slug {}",
                    args.data.prop("slug").to_text()
                ),
            )],
        ));
    }
    Ok(Some(args.data))
}
