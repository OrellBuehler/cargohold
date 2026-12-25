use std::time::Duration;

use cargohold::{
    Create, Document, DocumentExt, Error, FindById, LocalApi, Req, Result, TaskArgs, TaskOutput,
    UpdateById, Value, WorkflowArgs, document,
    js::{Js, Prop},
};

const JOBS: &str = "payload-jobs";

pub fn simple(title: impl Into<Value>) -> Create {
    Create::new("simple", document! { "title": title.into() }).override_access(true)
}

pub async fn create_simple(req: &Req, title: impl Into<Value>) -> Result<TaskOutput> {
    let simple = req.cms.create(simple(title).req(req)).await?;
    Ok(document! { "simpleID": simple["id"].clone() })
}

pub async fn create_or_fail(args: TaskArgs, title: String) -> Result<TaskOutput> {
    if args.input.prop("shouldFail").is_truthy() {
        return Err(Error::internal("Failed on purpose"));
    }
    create_simple(&args.req, title).await
}

pub fn job_message(args: &WorkflowArgs) -> String {
    args.job.prop("input").prop("message").to_text()
}

pub async fn change_input(
    req: &Req,
    job: &Document,
    change: impl FnOnce(&mut Document),
) -> Result<Document> {
    let id = job.id().unwrap_or_default();
    let find = FindById::new(JOBS, id.clone()).override_access(true);
    let job = req.cms.find_by_id(find).await?.unwrap_or_default();
    let mut input = job["input"].as_object().cloned().unwrap_or_default();
    change(&mut input);
    let update = UpdateById::new(JOBS, id, document! { "input": input });
    let job = req.cms.update_by_id(update.override_access(true)).await?;
    Ok(job["input"].as_object().cloned().unwrap_or_default())
}

pub async fn count(req: &Req, job: &Document, name: &str) -> Result<Document> {
    change_input(req, job, |input| {
        let count = input.get(name).and_then(Value::as_i64);
        input.insert(name.into(), count.map_or(0, |count| count + 1).into());
    })
    .await
}

pub async fn create_twice(args: WorkflowArgs, task: &str) -> Result<()> {
    count(&args.req, &args.job, "amountRetried").await?;
    let message = job_message(&args);
    let input = document! { "message": message.clone() };
    args.tasks.run(task, "1", input).await?;
    let input = document! { "message": message, "shouldFail": true };
    args.tasks.run(task, "2", input).await?;
    Ok(())
}

pub async fn start_and_complete(args: WorkflowArgs, prefix: &str) -> Result<()> {
    let input = args.job.prop("input");
    let delay = input.prop("delayMs").and_then(Value::as_u64);
    let resource = input.prop("resourceId").to_text();
    let id = args.job.prop("id").to_text();
    for (step, name, delay) in [
        ("step1", "started", delay.unwrap_or(100)),
        ("step2", "completed", 0),
    ] {
        let title = format!("{name}:{prefix}{resource}:{id}");
        let task = move |args: TaskArgs| {
            let title = title.clone();
            async move {
                args.req.cms.create(simple(title)).await?;
                tokio::time::sleep(Duration::from_millis(delay)).await;
                Ok::<_, Error>(())
            }
        };
        args.tasks.inline(step, Document::new(), task).await?;
    }
    Ok(())
}
