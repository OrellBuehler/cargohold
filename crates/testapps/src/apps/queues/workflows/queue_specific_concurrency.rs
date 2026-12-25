use cargohold::{
    Create, Document, LocalApi, Result, TaskArgs, WorkflowArgs,
    js::{Assign, Js, Prop, run_async, sleep},
};

pub async fn queue_specific_concurrency_handler(args: WorkflowArgs) -> Result<()> {
    let delay_ms = args.job.prop("input").prop("delayMs").defined_or(100);
    args.tasks
        .inline("step1", Document::new(), {
            let delay_ms = delay_ms.clone();
            move |args: TaskArgs| {
                let delay_ms = delay_ms.clone();
                run_async(async move {
                    args.req
                        .cms
                        .create(
                            Create::new(
                                "simple",
                                Document::new().with(
                                    "title",
                                    format!(
                                        "started:{}:{}:{}",
                                        args.job.prop("queue").to_text(),
                                        args.job.prop("input").prop("resourceId").to_text(),
                                        args.job.prop("id").to_text()
                                    ),
                                ),
                            )
                            .override_access(true),
                        )
                        .await?;
                    sleep(&delay_ms).await;
                    Ok(Document::new())
                })
            }
        })
        .await?;
    args.tasks
        .inline("step2", Document::new(), |args: TaskArgs| {
            run_async(async move {
                args.req
                    .cms
                    .create(
                        Create::new(
                            "simple",
                            Document::new().with(
                                "title",
                                format!(
                                    "completed:{}:{}:{}",
                                    args.job.prop("queue").to_text(),
                                    args.job.prop("input").prop("resourceId").to_text(),
                                    args.job.prop("id").to_text()
                                ),
                            ),
                        )
                        .override_access(true),
                    )
                    .await?;
                Ok(Document::new())
            })
        })
        .await?;
    Ok(())
}
