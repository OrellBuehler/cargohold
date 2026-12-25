use cargohold_contracts::{
    CancelJobs, Concurrency, ConcurrencyArgs, Document, Error, Function, QueueJob, Req, Result,
    Value, Where,
    db::{Create, DeleteMany, UpdateJobs},
    document, field,
};
use cargohold_hooks::reject_write_in_validation;

use super::{DEFAULT_QUEUE, JOBS, JobQueue, context, read_job};

pub(super) async fn is_allowed(rule: Option<&Function<Req, bool>>, req: &Req) -> Result<bool> {
    match rule {
        Some(rule) => rule.call(req.clone()).await,
        None => Ok(req.user.is_some()),
    }
}

pub(super) async fn check(rule: Option<&Function<Req, bool>>, req: &Req) -> Result<()> {
    if is_allowed(rule, req).await? {
        return Ok(());
    }
    Err(Error::forbidden(&req.i18n))
}

pub(super) async fn queue(req: &Req, args: QueueJob) -> Result<Document> {
    reject_write_in_validation(req)?;
    let config = &req.cms.config.jobs;
    if !args.override_access {
        check(config.access.queue.as_ref(), req).await?;
    }
    let named = |slug: &String| config.workflows.iter().find(|found| found.slug == *slug);
    let workflow = args.workflow.as_ref().and_then(named);
    let queue = args
        .queue
        .filter(|queue| !queue.is_empty())
        .or_else(|| workflow?.queue.clone().filter(|queue| !queue.is_empty()))
        .unwrap_or_else(|| DEFAULT_QUEUE.into());
    let concurrency: Option<&Concurrency> = match (&args.workflow, &args.task) {
        (Some(_), _) => workflow.and_then(|workflow| workflow.concurrency.as_ref()),
        (None, Some(slug)) => {
            let task = config.tasks.iter().find(|task| task.slug == *slug);
            task.and_then(|task| task.concurrency.as_ref())
        }
        (None, None) => None,
    };
    let mut data = Document::new();
    if let Some(concurrency) = concurrency {
        let key = concurrency.key.call(ConcurrencyArgs {
            input: args.input.clone(),
            queue: queue.clone(),
        });
        if !key.is_empty() {
            data.insert("concurrencyKey".into(), key.clone().into());
            if concurrency.supersedes {
                let pending = DeleteMany::new(JOBS).filter(Where::all_of([
                    field("concurrencyKey").equals(key),
                    field("processingUntil").exists(false),
                    field("completedAt").exists(false),
                ]));
                req.cms.db.delete_many(&context(req), pending).await?;
            }
        }
    }
    data.insert("input".into(), args.input.into());
    data.insert("queue".into(), queue.into());
    let values = [
        ("meta", args.meta.map(Value::from)),
        ("taskSlug", args.task.map(Value::from)),
        ("waitUntil", args.wait_until.map(Value::from)),
        ("workflowSlug", args.workflow.map(Value::from)),
    ];
    for (name, value) in values {
        if let Some(value) = value {
            data.insert(name.into(), value);
        }
    }
    let create = Create::new(JOBS, data);
    let mut job = req.cms.db.create(&context(req), create).await?;
    read_job(&mut job);
    Ok(job)
}

pub(super) async fn cancel(jobs: &JobQueue, req: &Req, args: CancelJobs) -> Result<()> {
    if !args.override_access {
        check(req.cms.config.jobs.access.cancel.as_ref(), req).await?;
    }
    let data = document! {
        "completedAt": Value::Null,
        "error": { "cancelled": true },
        "hasError": true,
        "processingUntil": Value::Null,
        "waitUntil": Value::Null,
    };
    let update = UpdateJobs::new(data).returning(false);
    let update = match args.id {
        Some(id) => update.id(id),
        None => {
            let mut filters = vec![
                args.filter,
                field("completedAt").exists(false),
                field("hasError").not_equals(true),
            ];
            filters.extend(args.queue.map(|queue| field("queue").equals(queue)));
            update.filter(Where::all_of(filters))
        }
    };
    jobs.update_jobs(req, update).await?;
    Ok(())
}
