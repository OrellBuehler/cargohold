use cargohold::{
    Create, Document, LocalApi, Result, TaskArgs, WorkflowArgs,
    js::{Assign, Prop, run_async},
};

pub async fn sub_task_handler(args: WorkflowArgs) -> Result<()> {
    args.tasks
        .inline(
            "create two docs",
            Document::new().with("message", args.job.prop("input").prop("message")),
            |args: TaskArgs| {
                run_async(async move {
                    let source = args
                        .tasks
                        .inline("create doc 1", Document::new(), {
                            let input = args.input.clone();
                            move |args: TaskArgs| {
                                let input = input.clone();
                                run_async(async move {
                                    let new_simple = args
                                        .req
                                        .cms
                                        .create(
                                            Create::new(
                                                "simple",
                                                Document::new()
                                                    .with("title", input.prop("message")),
                                            )
                                            .req(&args.req)
                                            .override_access(true),
                                        )
                                        .await?;
                                    Ok(Document::new().with("newSimple", &new_simple))
                                })
                            }
                        })
                        .await?;
                    let source_2 = args
                        .tasks
                        .inline("create doc 2", Document::new(), {
                            let input = args.input.clone();
                            move |args: TaskArgs| {
                                let input = input.clone();
                                run_async(async move {
                                    let new_simple2 = args
                                        .req
                                        .cms
                                        .create(
                                            Create::new(
                                                "simple",
                                                Document::new()
                                                    .with("title", input.prop("message")),
                                            )
                                            .req(&args.req)
                                            .override_access(true),
                                        )
                                        .await?;
                                    Ok(Document::new().with("newSimple2", &new_simple2))
                                })
                            }
                        })
                        .await?;
                    Ok(Document::new()
                        .with("simpleID1", source.prop("newSimple").prop("id"))
                        .with("simpleID2", source_2.prop("newSimple2").prop("id")))
                })
            },
        )
        .await?;
    Ok(())
}
