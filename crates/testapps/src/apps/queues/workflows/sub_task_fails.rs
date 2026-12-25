use std::sync::{Arc, Mutex, PoisonError};

use cargohold::{
    Create, Document, Error, LocalApi, Req, Result, TaskArgs, UpdateById, WorkflowArgs,
    js::{Assign, Js, Prop, add, run_async},
    json,
};

type SharedJob = Arc<Mutex<Document>>;

pub async fn sub_task_fails_handler(args: WorkflowArgs) -> Result<()> {
    let job: SharedJob = Arc::new(Mutex::new(Document::clone(&args.job)));
    args.tasks
        .inline(
            "create two docs",
            Document::new().with("message", args.job.prop("input").prop("message")),
            move |args: TaskArgs| run_async(create_two_docs(args, job.clone())),
        )
        .await?;
    Ok(())
}

async fn create_two_docs(args: TaskArgs, job: SharedJob) -> Result<Document> {
    let title = args.input.prop("message").to_json();
    let first_job = job.clone();
    let source = args
        .tasks
        .inline(
            "create doc 1 - succeeds",
            Document::new(),
            move |args: TaskArgs| {
                let (job, title) = (first_job.clone(), title.clone());
                run_async(async move {
                    let new_simple = args
                        .req
                        .cms
                        .create(
                            Create::new("simple", Document::new().with("title", title))
                                .req(&args.req)
                                .override_access(true),
                        )
                        .await?;
                    count_try(&args.req, &job, "amountTask1Retried").await?;
                    Ok(Document::new().with("newSimple", &new_simple))
                })
            },
        )
        .await?;
    args.tasks
        .inline(
            "create doc 2 - fails",
            Document::new(),
            move |args: TaskArgs| {
                let job = job.clone();
                run_async(async move {
                    count_try(&args.req, &job, "amountTask2Retried").await?;
                    Err::<Document, _>(Error::internal("Failed on purpose").with_name("Error"))
                })
            },
        )
        .await?;
    Ok(Document::new().with("simpleID1", source.prop("newSimple").prop("id")))
}

async fn count_try(req: &Req, job: &SharedJob, name: &str) -> Result<()> {
    let current = job.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let input = current.prop("input");
    let tries = match input.prop(name).is_undefined() {
        true => json!(0),
        false => add(input.prop(name), 1).to_json().unwrap_or_default(),
    };
    let updated = req
        .cms
        .update_by_id(
            UpdateById::new(
                "payload-jobs",
                current.prop("id").to_id(),
                Document::new().with("input", Document::new().with_all(input).with(name, tries)),
            )
            .override_access(true),
        )
        .await?;
    job.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .assign("input", updated.prop("input"));
    Ok(())
}
