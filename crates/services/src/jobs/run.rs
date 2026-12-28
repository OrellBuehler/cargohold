use std::{collections::HashSet, sync::Arc, time::Duration};

use cargohold_contracts::{
    Document, DocumentExt, Error, Id, ProcessingOrder, Req, Result, RunJobs, RunJobsResult, Select,
    Sort, Value, Where, Workflow, WorkflowArgs,
    db::{DbContext, DeleteMany, Find, UpdateJobs},
    document, field, js_date_string, json, record_error, spans,
};
use tokio::{sync::oneshot, task::JoinSet, time::timeout};
use tracing::{Instrument, Span, field::Empty, info_span};

use super::{
    DEFAULT_QUEUE, JOBS, JobQueue, Silent,
    errors::{is_aborted, is_cancelled},
    queue::check,
    read_job,
    runner::{Outcome, Runner},
};

pub(super) async fn run(jobs: &JobQueue, req: Req, args: RunJobs) -> Result<RunJobsResult> {
    if !args.override_access {
        check(req.cms.config.jobs.access.run.as_ref(), &req).await?;
    }
    let jobs = jobs.clone();
    let run = async move { claim_and_run(&jobs, &req, args).await };
    match tokio::spawn(run.in_current_span()).await {
        Ok(result) => result,
        Err(_) => Err(Error::internal("Running the jobs panicked")),
    }
}

fn random_token() -> Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|error| Error::internal(error.to_string()))?;
    let hex = format!(
        "{:032x}",
        u128::from_be_bytes(random) & !(0xf << 76) & !(0x3 << 62) | (0x4 << 76) | (0x2 << 62)
    );
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    Ok(parts.join("-"))
}

fn key_of(job: &Document) -> Option<&str> {
    job.text("concurrencyKey").filter(|key| !key.is_empty())
}

fn outside(req: &Req) -> DbContext {
    DbContext {
        transaction: None,
        i18n: req.i18n.clone(),
    }
}

async fn running_keys(req: &Req, filters: Vec<Where>) -> Result<Vec<Value>> {
    let find = Find::new(JOBS)
        .limit(0)
        .pagination(false)
        .select(Select::include(["concurrencyKey"]))
        .filter(Where::all_of(filters));
    let running = req.cms.db.find(&outside(req), find).await?.docs;
    let mut keys: Vec<Value> = running.iter().filter_map(key_of).map(Value::from).collect();
    keys.dedup();
    Ok(keys)
}

async fn order(req: &Req, args: &RunJobs) -> Result<Sort> {
    if let Some(order) = &args.processing_order {
        return Ok(order.clone());
    }
    let order = match &req.cms.config.jobs.processing_order {
        None => None,
        Some(ProcessingOrder::Sort(sort)) => Some(sort.clone()),
        Some(ProcessingOrder::Function(order)) => Some(order.call(args.clone()).await?),
        Some(ProcessingOrder::Queues { default, queues }) => {
            let queue = args.queue.as_deref().unwrap_or(DEFAULT_QUEUE);
            let own = queues.get(queue).filter(|_| !args.all_queues);
            own.or(default.as_ref()).cloned()
        }
    };
    let own = || req.cms.config.collection(JOBS)?.default_sort.clone();
    Ok(order.or_else(own).unwrap_or_else(|| "createdAt".into()))
}

async fn claim(jobs: &JobQueue, req: &Req, args: &RunJobs, token: &str) -> Result<Vec<Document>> {
    let config = &req.cms.config.jobs;
    let now = jobs.now();
    let iso = js_date_string(now);
    let is_due = Where::all_of([
        field("completedAt").exists(false),
        field("hasError").not_equals(true),
        Where::any_of([
            field("waitUntil").exists(false),
            field("waitUntil").less_than(iso.clone()),
        ]),
    ]);
    let mut filters = vec![
        is_due.clone(),
        Where::any_of([
            field("processingUntil").exists(false),
            field("processingUntil").less_than_equal(iso.clone()),
        ]),
    ];
    match &args.id {
        Some(id) => filters.push(field("id").equals(id.clone())),
        None if args.all_queues => {}
        None => {
            let queue = args.queue.as_deref().unwrap_or(DEFAULT_QUEUE);
            filters.push(field("queue").equals(queue));
        }
    }
    if !args.filter.is_empty() {
        filters.push(args.filter.clone());
    }
    if has_concurrency(req) {
        let running = vec![
            field("processingUntil").greater_than(iso),
            field("concurrencyKey").exists(true),
        ];
        let running = running_keys(req, running).await?;
        if !running.is_empty() {
            filters.push(Where::any_of([
                field("concurrencyKey").exists(false),
                field("concurrencyKey").not_in(running),
            ]));
        }
    }
    let update = UpdateJobs::new(document! {
        "processingToken": token,
        "processingUntil": js_date_string(now + config.processing_lease.duration),
    })
    .filter(Where::all_of(filters));
    let update = match args.id {
        Some(_) => update.limit(1),
        None => update
            .limit(args.limit.unwrap_or(10))
            .sort(order(req, args).await?),
    };
    let claimed = jobs.update_jobs(req, update).await?;
    still_due(jobs, req, token, claimed, is_due).await
}

async fn still_due(
    queue: &JobQueue,
    req: &Req,
    token: &str,
    claimed: Vec<Document>,
    is_due: Where,
) -> Result<Vec<Document>> {
    if claimed.is_empty() {
        return Ok(claimed);
    }
    let ids: Vec<_> = claimed.iter().map(|job| job["id"].clone()).collect();
    let find = Find::new(JOBS)
        .limit(0)
        .pagination(false)
        .filter(Where::all_of([
            field("id").is_in(ids.clone()),
            field("processingToken").equals(token),
            is_due,
        ]));
    let mut due = req.cms.db.find(&outside(req), find).await?.docs;
    due.iter_mut().for_each(read_job);
    due.sort_by_key(|job| ids.iter().position(|id| *id == job["id"]));
    let finished = ids
        .into_iter()
        .filter(|id| due.iter().all(|job| job["id"] != *id))
        .collect();
    release(queue, req, token, finished).await?;
    Ok(due)
}

async fn release(queue: &JobQueue, req: &Req, token: &str, ids: Vec<Value>) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let update = UpdateJobs::new(document! { "processingUntil": Value::Null })
        .returning(false)
        .filter(held(queue, req, token, ids));
    queue.update_jobs(req, update).await.map(drop)
}

fn has_concurrency(req: &Req) -> bool {
    let config = &req.cms.config.jobs;
    config.tasks.iter().any(|task| task.concurrency.is_some())
        || config
            .workflows
            .iter()
            .any(|workflow| workflow.concurrency.is_some())
}

async fn one_per_key(
    queue: &JobQueue,
    req: &Req,
    token: &str,
    jobs: Vec<Document>,
) -> Result<Vec<Document>> {
    let keys: Vec<Value> = jobs.iter().filter_map(key_of).map(Value::from).collect();
    if keys.is_empty() {
        return Ok(jobs);
    }
    let others = vec![
        field("concurrencyKey").is_in(keys),
        field("processingToken").not_equals(token),
        field("processingUntil").greater_than(queue.iso_now()),
    ];
    let running = running_keys(req, others).await?;
    let mut seen: HashSet<_> = running.iter().filter_map(Value::as_str).collect();
    let (kept, released): (Vec<_>, Vec<_>) = jobs
        .iter()
        .partition(|job| key_of(job).is_none_or(|key| seen.insert(key)));
    let released = released.iter().map(|job| job["id"].clone()).collect();
    release(queue, req, token, released).await?;
    Ok(kept.into_iter().cloned().collect())
}

async fn claim_exclusively(
    queue: &JobQueue,
    req: &Req,
    args: &RunJobs,
    token: &str,
) -> Result<Vec<Document>> {
    for attempt in 0..5 {
        let jobs = claim(queue, req, args, token).await?;
        if jobs.is_empty() || !has_concurrency(req) {
            return Ok(jobs);
        }
        let jobs = one_per_key(queue, req, token, jobs).await?;
        if !jobs.is_empty() {
            return Ok(jobs);
        }
        let mut random = [0];
        getrandom::fill(&mut random).map_err(|error| Error::internal(error.to_string()))?;
        let pause = u64::from(random[0]) % (8 << attempt);
        tokio::time::sleep(Duration::from_millis(pause)).await;
    }
    Ok(Vec::new())
}

fn held(queue: &JobQueue, req: &Req, token: &str, ids: Vec<Value>) -> Where {
    let buffer = req.cms.config.jobs.processing_lease.safety_buffer;
    Where::all_of([
        field("id").is_in(ids),
        field("processingToken").equals(token),
        field("processingUntil").greater_than(js_date_string(queue.now() + buffer)),
    ])
}

async fn renew_leases(
    queue: JobQueue,
    req: Req,
    token: String,
    ids: Vec<Value>,
    is_silent: bool,
    mut stop: oneshot::Receiver<()>,
) {
    let duration = req.cms.config.jobs.processing_lease.duration;
    let pause = Duration::from_millis(u64::try_from(duration / 3).unwrap_or(0).max(1));
    while timeout(pause, &mut stop).await.is_err() {
        let data = document! { "processingUntil": js_date_string(queue.now() + duration) };
        let update =
            UpdateJobs::new(data)
                .returning(false)
                .filter(held(&queue, &req, &token, ids.clone()));
        if let Err(error) = queue.update_jobs(&req, update).await
            && !is_silent
        {
            tracing::error!("Failed to renew job processing leases: {error}");
        }
    }
}

fn single_task(slug: &str) -> Workflow {
    let slug = slug.to_string();
    Workflow::new("singleTask").handler(move |args: WorkflowArgs| {
        let input = args.job.get("input").and_then(Value::as_object).cloned();
        let task = args.tasks.run(&*slug, "1", input.unwrap_or_default());
        async move { task.await.map(|_| ()) }
    })
}

fn job_span(job: &Document) -> Span {
    let text = |name| job.text(name).filter(|text| !text.is_empty());
    let name = text("workflowSlug").or(text("taskSlug")).unwrap_or("job");
    info_span!(
        spans::JOB,
        otel.name = format!("job {name}"),
        otel.kind = "consumer",
        otel.status_code = Empty,
        otel.status_description = Empty,
        cargohold.job.id = job.id().map(|id| id.to_string()),
        cargohold.job.name = name,
        cargohold.job.queue = text("queue"),
        cargohold.job.outcome = Empty,
        error.type = Empty,
    )
}

async fn run_job(
    queue: JobQueue,
    req: Req,
    silent: Silent,
    job: Document,
) -> Result<Option<(Id, Outcome)>> {
    let span = job_span(&job);
    let run = attempt_job(queue, req, silent, job);
    let result = run.instrument(span.clone()).await;
    match &result {
        Ok(Some((_, outcome))) => {
            span.record("cargohold.job.outcome", outcome.as_str());
            if *outcome != Outcome::Success {
                span.record("otel.status_code", "ERROR");
            }
        }
        Ok(None) => {
            span.record("cargohold.job.outcome", "aborted");
        }
        Err(error) => record_error(&span, error),
    }
    result
}

async fn attempt_job(
    queue: JobQueue,
    req: Req,
    silent: Silent,
    job: Document,
) -> Result<Option<(Id, Outcome)>> {
    let config = &req.cms.config.jobs;
    let slug = |name| job.text(name).filter(|slug| !slug.is_empty());
    let (workflow, missing) = match (slug("workflowSlug"), slug("taskSlug")) {
        (Some(slug), _) => {
            let workflow = config.workflows.iter().find(|found| found.slug == slug);
            (workflow.cloned(), format!("Workflow '{slug}'"))
        }
        (None, Some(slug)) => {
            let is_known = config.tasks.iter().any(|task| task.slug == slug);
            let workflow = is_known.then(|| single_task(slug));
            (workflow, format!("Task '{slug}'"))
        }
        (None, None) => {
            let message = "Job must have either a workflowSlug or a taskSlug";
            return Err(Error::internal(message));
        }
    };
    let is_known = workflow.is_some();
    let runner = Arc::new(Runner::new(
        queue,
        req.clone(),
        silent,
        workflow.unwrap_or_default(),
        job,
    ));
    let mut outcome = if is_known {
        runner.run().await
    } else {
        let message = format!("{missing} is not registered in payload.config.jobs.");
        runner.give_up(&message).await
    };
    if let Err(error) = &outcome
        && is_cancelled(error)
    {
        outcome = runner.cancelled(&error.message).await;
    }
    match outcome {
        Ok(outcome) => Ok(Some((runner.id.clone(), outcome))),
        Err(error) if is_aborted(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

async fn run_all(
    queue: &JobQueue,
    req: &Req,
    silent: Silent,
    jobs: Vec<Document>,
    is_sequential: bool,
) -> Result<Vec<(Id, Outcome)>> {
    let mut outcomes = Vec::new();
    if is_sequential {
        for job in jobs {
            outcomes.extend(run_job(queue.clone(), req.clone(), silent, job).await?);
        }
        return Ok(outcomes);
    }
    let ids: Vec<_> = jobs.iter().filter_map(DocumentExt::id).collect();
    let mut running = JoinSet::new();
    for job in jobs {
        running.spawn(run_job(queue.clone(), req.clone(), silent, job));
    }
    let mut failed = None;
    for outcome in running.join_all().await {
        match outcome {
            Ok(outcome) => outcomes.extend(outcome),
            Err(error) => failed = failed.or(Some(error)),
        }
    }
    outcomes.sort_by_key(|(id, _)| ids.iter().position(|known| known == id));
    match failed {
        Some(error) => Err(error),
        None => Ok(outcomes),
    }
}

async fn claim_and_run(queue: &JobQueue, req: &Req, args: RunJobs) -> Result<RunJobsResult> {
    let silent = Silent::new(args.silent.as_ref());
    let token = random_token()?;
    let jobs = claim_exclusively(queue, req, &args, &token).await?;
    if jobs.is_empty() {
        return Ok(RunJobsResult {
            no_jobs_remaining: true,
            ..RunJobsResult::default()
        });
    }
    if !silent.info {
        let has_run = |job: &&Document| job.get("totalTried").and_then(Value::as_i64) > Some(0);
        let retrying = jobs.iter().filter(has_run).count();
        let new = jobs.len() - retrying;
        tracing::info!(new, retrying, "Running {} jobs.", jobs.len());
    }
    let ids = jobs.iter().map(|job| job["id"].clone()).collect();
    let (stop, stopped) = oneshot::channel();
    let heartbeat = renew_leases(
        queue.clone(),
        req.clone(),
        token,
        ids,
        silent.error,
        stopped,
    );
    tokio::spawn(heartbeat);
    let outcomes = run_all(queue, req, silent, jobs, args.sequential).await;
    let _ = stop.send(());
    let outcomes = outcomes?;

    let is = |wanted: Outcome| move |(_, outcome): &&(Id, Outcome)| *outcome == wanted;
    let completed: Vec<_> = outcomes
        .iter()
        .filter(is(Outcome::Success))
        .map(|(id, _)| Value::from(id.clone()))
        .collect();
    if req.cms.config.jobs.delete_job_on_complete && !completed.is_empty() {
        let delete = DeleteMany::new(JOBS).filter(field("id").is_in(completed));
        if let Err(error) = req.cms.db.delete_many(&outside(req), delete).await
            && !silent.error
        {
            tracing::error!("Failed to delete completed jobs: {error}");
        }
    }
    let status =
        |(id, outcome): &(Id, Outcome)| (id.to_string(), json!({ "status": outcome.as_str() }));
    let remaining = outcomes.iter().filter(is(Outcome::Error)).count();
    Ok(RunJobsResult {
        job_status: Some(outcomes.iter().map(status).collect()),
        no_jobs_remaining: false,
        remaining_jobs_from_queried: i64::try_from(remaining).unwrap_or(i64::MAX),
    })
}
