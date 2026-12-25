use cargohold::{
    Document, LocalApi, Result, UpdateById, WorkflowArgs,
    js::{Assign, Js, Prop, add},
    json,
};

pub async fn workflow_retries2_tasks_retries_undefined_handler(args: WorkflowArgs) -> Result<()> {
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
                        "amountRetried",
                        if !job.prop("input").prop("amountRetried").is_undefined() {
                            Some(add(job.prop("input").prop("amountRetried"), 1))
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
    args.tasks
        .run(
            "CreateSimpleRetriesUndefined",
            "1",
            Document::new().with("message", job.prop("input").prop("message")),
        )
        .await?;
    args.tasks
        .run(
            "CreateSimpleRetriesUndefined",
            "2",
            Document::new()
                .with("message", job.prop("input").prop("message"))
                .with("shouldFail", true),
        )
        .await?;
    Ok(())
}
