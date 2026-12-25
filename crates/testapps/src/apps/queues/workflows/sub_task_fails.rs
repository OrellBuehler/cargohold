use cargohold::{
    Create, Document, Error, LocalApi, Result, TaskArgs, UpdateById, WorkflowArgs,
    js::{Assign, Js, Prop, add, run_async},
    json,
};

pub async fn sub_task_fails_handler(args: WorkflowArgs) -> Result<()> {
    args.tasks
        .inline(
            "create two docs",
            Document::new().with("message", args.job.prop("input").prop("message")),
            |args: TaskArgs| {
                run_async(async move {
                    let source = args
                        .tasks
                        .inline("create doc 1 - succeeds", Document::new(), {
                            let input = args.input.clone();
                            move |args: TaskArgs| {
                                let input = input.clone();
                                run_async(async move {
                                    let mut job = Document::clone(&args.job);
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
                                    let updated_job = args
                                        .req
                                        .cms
                                        .update_by_id(
                                            UpdateById::new(
                                                "payload-jobs",
                                                job.prop("id").to_id(),
                                                Document::new().with(
                                                    "input",
                                                    Document::new()
                                                        .with_all(job.prop("input"))
                                                        .with(
                                                            "amountTask1Retried",
                                                            if !job
                                                                .prop("input")
                                                                .prop("amountTask1Retried")
                                                                .is_undefined()
                                                            {
                                                                Some(add(
                                                                    job.prop("input")
                                                                        .prop("amountTask1Retried"),
                                                                    1,
                                                                ))
                                                            } else {
                                                                Some(json!(0))
                                                            },
                                                        ),
                                                ),
                                            )
                                            .override_access(true),
                                        )
                                        .await?;
                                    job.assign("input", updated_job.prop("input"));
                                    Ok(Document::new().with("newSimple", &new_simple))
                                })
                            }
                        })
                        .await?;
                    args.tasks
                        .inline("create doc 2 - fails", Document::new(), |args: TaskArgs| {
                            run_async::<Document>(async move {
                                let mut job = Document::clone(&args.job);
                                let updated_job = args
                                    .req
                                    .cms
                                    .update_by_id(
                                        UpdateById::new(
                                            "payload-jobs",
                                            job.prop("id").to_id(),
                                            Document::new().with(
                                                "input",
                                                Document::new().with_all(job.prop("input")).with(
                                                    "amountTask2Retried",
                                                    if !job
                                                        .prop("input")
                                                        .prop("amountTask2Retried")
                                                        .is_undefined()
                                                    {
                                                        Some(add(
                                                            job.prop("input")
                                                                .prop("amountTask2Retried"),
                                                            1,
                                                        ))
                                                    } else {
                                                        Some(json!(0))
                                                    },
                                                ),
                                            ),
                                        )
                                        .override_access(true),
                                    )
                                    .await?;
                                job.assign("input", updated_job.prop("input"));
                                Err(Error::internal("Failed on purpose").with_name("Error"))
                            })
                        })
                        .await?;
                    Ok(Document::new().with("simpleID1", source.prop("newSimple").prop("id")))
                })
            },
        )
        .await?;
    Ok(())
}
