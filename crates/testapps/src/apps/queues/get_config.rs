use cargohold::{
    AfterChangeArgs, Collection, Document, LocalApi, QueueJob, Result, document, js::Js,
};

pub async fn posts_after_change(args: AfterChangeArgs) -> Result<Option<Document>> {
    let workflow = match args.req.context.get("useJSONWorkflow").is_truthy() {
        true => "updatePostJSONWorkflow",
        false => "updatePost",
    };
    let input = document! { "message": "hello", "post": args.doc["id"].clone() };
    let job = QueueJob::new().workflow(workflow).input(input);
    let job = job.override_access(true).req(&args.req);
    args.req.cms.queue(job).await?;
    Ok(None)
}

pub fn jobs_collection_overrides(mut args: Collection) -> Collection {
    args.admin.hidden = Some(false.into());
    args
}
