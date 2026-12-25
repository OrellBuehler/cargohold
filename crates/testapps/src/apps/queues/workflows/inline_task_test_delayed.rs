use cargohold::{
    Create, Document, LocalApi, Result, TaskArgs, WorkflowArgs,
    js::{Assign, Prop, run_async, sleep},
};

pub async fn inline_task_test_delayed_handler(args: WorkflowArgs) -> Result<()> {
    args.tasks
        .inline(
            "1",
            Document::new().with("message", args.job.prop("input").prop("message")),
            |args: TaskArgs| {
                run_async(async move {
                    sleep(100).await;
                    let new_simple = args
                        .req
                        .cms
                        .create(
                            Create::new(
                                "simple",
                                Document::new().with("title", args.input.prop("message")),
                            )
                            .req(&args.req)
                            .override_access(true),
                        )
                        .await?;
                    sleep(100).await;
                    Ok(Document::new().with("simpleID", new_simple.prop("id")))
                })
            },
        )
        .await?;
    Ok(())
}
