use cargohold::{
    Backoff, BackoffKind, Create, DeleteById, Document, Error, Function, LocalApi, Result, Retries,
    RunTask, TaskArgs, TaskReference, UpdateById, WorkflowArgs, document,
    js::{Assign, Js, Prop, add, run_async},
    json, now_iso,
};

pub async fn retries_backoff_test_handler(args: WorkflowArgs) -> Result<()> {
    let mut job = Document::clone(&args.job);
    let new_job = args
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
    job.assign("input", new_job.prop("input"));
    args.tasks
        .start(RunTask {
            id: "1".into(),
            input: Document::new(),
            retries: Some(Retries::new().attempts(4).backoff(Backoff {
                delay: Some(300),
                kind: BackoffKind::Exponential,
            })),
            task: TaskReference::Inline(Function::new({
                let job = job.clone();
                move |args: TaskArgs| {
                    let mut job = job.clone();
                    run_async(async move {
                        let total_tried = job
                            .prop("taskStatus")
                            .prop("inline")
                            .prop("1")
                            .prop("totalTried")
                            .truthy_or(0);
                        let source = args
                            .req
                            .cms
                            .create(
                                Create::new("simple", document! { "title": "should not exist" })
                                    .req(&args.req)
                                    .override_access(true),
                            )
                            .await?;
                        if !job.prop("input").prop("timeTried").is_truthy() {
                            job.assign_at(&["input", "timeTried"], json!({}));
                        }
                        job.assign_at(&["input", "timeTried", &total_tried.to_text()], now_iso());
                        let updated = args
                            .req
                            .cms
                            .update_by_id(
                                UpdateById::new(
                                    "payload-jobs",
                                    job.prop("id").to_id(),
                                    Document::new().with("input", job.prop("input")),
                                )
                                .override_access(true),
                            )
                            .await?;
                        job.assign("input", updated.prop("input"));
                        if total_tried.to_number() < 4.0 {
                            args.req
                                .cms
                                .delete_by_id(
                                    DeleteById::new("simple", source.prop("id").to_id())
                                        .req(&args.req)
                                        .override_access(true),
                                )
                                .await?;
                            return Err(Error::internal("Failed on purpose").with_name("Error"));
                        }
                        Ok(Document::new())
                    })
                }
            })),
        })
        .await?;
    Ok(())
}
