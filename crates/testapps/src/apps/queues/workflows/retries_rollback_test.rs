use cargohold::{
    Create, Document, Error, Function, LocalApi, Result, Retries, RunTask, TaskArgs, TaskReference,
    UpdateById, WorkflowArgs, document,
    js::{Assign, Js, Prop, add, run_async},
    json,
};

pub async fn retries_rollback_test_handler(args: WorkflowArgs) -> Result<()> {
    args.req
        .cms
        .update_by_id(
            UpdateById::new(
                "payload-jobs",
                args.job.prop("id").to_id(),
                Document::new().with(
                    "input",
                    Document::new().with_all(args.job.prop("input")).with(
                        "amountRetried",
                        if !args.job.prop("input").prop("amountRetried").is_undefined() {
                            Some(add(args.job.prop("input").prop("amountRetried"), 1))
                        } else {
                            Some(json!(0))
                        },
                    ),
                ),
            )
            .override_access(true),
        )
        .await?;
    args.tasks
        .inline("1", Document::new(), |args: TaskArgs| {
            run_async(async move {
                let new_simple = args
                    .req
                    .cms
                    .create(
                        Create::new(
                            "simple",
                            Document::new().with("title", args.job.prop("input").prop("message")),
                        )
                        .req(&args.req)
                        .override_access(true),
                    )
                    .await?;
                Ok(Document::new().with("simpleID", new_simple.prop("id")))
            })
        })
        .await?;
    args.tasks
        .start(RunTask {
            id: "2".into(),
            input: Document::new(),
            retries: Some(Retries::new().attempts(4)),
            task: TaskReference::Inline(Function::new(|args: TaskArgs| {
                run_async::<Document>(async move {
                    args.req
                        .cms
                        .create(
                            Create::new("simple", document! { "title": "should not exist" })
                                .req(&args.req)
                                .override_access(true),
                        )
                        .await?;
                    Err(Error::internal("Failed on purpose").with_name("Error"))
                })
            })),
        })
        .await?;
    Ok(())
}
