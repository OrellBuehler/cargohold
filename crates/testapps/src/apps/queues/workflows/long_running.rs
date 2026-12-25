use cargohold::{
    Create, Document, LocalApi, Result, TaskArgs, WorkflowArgs,
    js::{Assign, Js, Prop, run_async, sleep},
};

pub async fn long_running_handler(args: WorkflowArgs) -> Result<()> {
    for i in 0..4 {
        args.tasks
            .inline(i.to_string().to_string(), Document::new(), |_: TaskArgs| {
                run_async(async move {
                    sleep(500).await;
                    Ok(Document::new())
                })
            })
            .await?;
    }
    if args.tasks.job().prop("input").prop("postTitle").is_truthy() {
        args.req
            .cms
            .create(
                Create::new(
                    "posts",
                    Document::new().with("title", args.tasks.job().prop("input").prop("postTitle")),
                )
                .req(&args.req)
                .override_access(true),
            )
            .await?;
    }
    Ok(())
}
