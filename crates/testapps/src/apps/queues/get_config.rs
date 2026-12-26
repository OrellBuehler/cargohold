use cargohold::{
    AfterChangeArgs, Collection, Document, LocalApi, QueueJob, Result,
    js::{Assign, Js, Prop},
};

pub async fn posts_after_change(args: AfterChangeArgs) -> Result<Option<Document>> {
    args.req
        .cms
        .queue(
            QueueJob::new()
                .input(
                    Document::new()
                        .with("message", "hello")
                        .with("post", args.doc.prop("id")),
                )
                .req(&args.req)
                .workflow(
                    (if args.req.context.get("useJSONWorkflow").is_truthy() {
                        "updatePostJSONWorkflow"
                    } else {
                        "updatePost"
                    })
                    .to_string(),
                )
                .override_access(true),
        )
        .await?;
    Ok(None)
}

pub fn jobs_collection_overrides(mut args: Collection) -> Collection {
    args.admin.hidden = Some(false.into());
    args
}
