use cargohold::{
    AfterChangeArgs, Document, LocalApi, QueueJob, Result,
    js::{Assign, Js, Prop},
};

pub async fn queue_sync(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.req.context.get("skipsSync").is_truthy()
        || args.previous_doc.prop("state").is(args.doc.prop("state"))
    {
        return Ok(Some(args.doc));
    }
    args.req
        .cms
        .queue(
            QueueJob::new()
                .input(Document::new().with("order", args.doc.prop("id")))
                .req(&args.req)
                .task("sync"),
        )
        .await?;
    Ok(Some(args.doc))
}
