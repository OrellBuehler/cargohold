use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use cargohold_contracts::{
    AfterScheduleArgs, BeforeScheduleArgs, Document, Error, Function, HandleSchedules,
    HandledSchedules, Jobs, QueueJob, Queueable, Req, Result, ScheduleDecision, ScheduleOutcome,
    Select, Value, Where,
    db::{Count, CreateGlobal, DeleteMany, Find, FindGlobal, UpdateGlobal},
    document, field, js_date_string,
};
use cargohold_fields::parse_date;
use cargohold_hooks::reject_write_in_validation;

use super::{DEFAULT_QUEUE, JOBS, JobQueue, STATS, context, cron, queue::queue};

#[derive(Clone, Debug, Default)]
pub struct RunnableJobs {
    pub only_scheduled: bool,
    pub queue: String,
    pub task_slug: Option<String>,
    pub workflow_slug: Option<String>,
}

fn unfinished(jobs: RunnableJobs) -> Where {
    let mut filters = vec![
        field("queue").equals(jobs.queue),
        field("completedAt").exists(false),
        field("error").exists(false),
    ];
    if let Some(slug) = jobs.task_slug {
        filters.push(field("taskSlug").equals(slug));
    } else if let Some(slug) = jobs.workflow_slug {
        filters.push(field("workflowSlug").equals(slug));
    }
    if jobs.only_scheduled {
        filters.push(field("meta.scheduled").equals(true));
    }
    Where::all_of(filters)
}

pub async fn count_runnable_or_active_jobs(req: &Req, jobs: RunnableJobs) -> Result<i64> {
    let count = Count::new(JOBS).filter(unfinished(jobs));
    Ok(req.cms.db.count(&context(req), count).await?.total_docs)
}

fn slugs(queueable: &Queueable) -> (Option<String>, Option<String>) {
    let task = queueable.task_config.as_ref().map(|task| task.slug.clone());
    let workflow = queueable.workflow_config.as_ref();
    (task, workflow.map(|workflow| workflow.slug.clone()))
}

fn scheduled_jobs(queueable: &Queueable) -> RunnableJobs {
    let (task_slug, workflow_slug) = slugs(queueable);
    RunnableJobs {
        only_scheduled: true,
        queue: queueable.schedule_config.queue.clone(),
        task_slug,
        workflow_slug,
    }
}

async fn is_only_job(req: &Req, queueable: &Queueable, job: &Document) -> Result<bool> {
    let find = Find::new(JOBS)
        .filter(unfinished(scheduled_jobs(queueable)))
        .limit(0)
        .pagination(false)
        .select(Select::include(["processingUntil"]))
        .sort("id");
    let jobs = req.cms.db.find(&context(req), find).await?.docs;
    let is_running = |job: &Document| !job.get("processingUntil").is_none_or(Value::is_null);
    let first = jobs.iter().find(|job| is_running(job)).or(jobs.first());
    let first = first.map(|job| job["id"].clone());
    let ids = jobs.iter().map(|job| job["id"].clone());
    let others: Vec<_> = ids.filter(|id| Some(id) != first.as_ref()).collect();
    if !others.is_empty() {
        let filter = field("id").is_in(others);
        let delete =
            DeleteMany::new(JOBS).filter(filter.and(field("processingUntil").exists(false)));
        req.cms.db.delete_many(&context(req), delete).await?;
    }
    Ok(first.as_ref() == job.get("id"))
}

async fn before_schedule(args: BeforeScheduleArgs) -> Result<ScheduleDecision> {
    let jobs = scheduled_jobs(&args.queueable);
    Ok(ScheduleDecision {
        input: Some(Document::new()),
        should_schedule: count_runnable_or_active_jobs(&args.req, jobs).await? == 0,
        wait_until: args.queueable.wait_until,
    })
}

fn child<'a>(parent: &'a mut Document, name: &str) -> &'a mut Document {
    let value = parent.entry(name).or_insert(Value::Null);
    if !value.is_object() {
        *value = Document::new().into();
    }
    match value {
        Value::Object(child) => child,
        _ => unreachable!(),
    }
}

async fn find_stats(req: &Req) -> Result<Option<Document>> {
    let stats = req
        .cms
        .db
        .find_global(&context(req), FindGlobal::new(STATS))
        .await?;
    Ok(stats.filter(|stats| !stats.is_empty()))
}

async fn after_schedule(jobs: Arc<JobQueue>, args: AfterScheduleArgs) -> Result<()> {
    let req = &args.req;
    let now = jobs.iso_now();
    let stored = find_stats(req).await?;
    let is_new = stored.is_none();
    let mut data = Document::new();
    if let Some(stats) = stored.and_then(|mut stored| stored.shift_remove("stats")) {
        data.insert("stats".into(), stats);
    }
    let queues = child(child(child(&mut data, "stats"), "scheduledRuns"), "queues");
    let queue = child(queues, &args.queueable.schedule_config.queue);
    let run = document! { "lastScheduledRun": now.clone() };
    match slugs(&args.queueable) {
        (Some(task), _) => child(queue, "tasks").insert(task, run.into()),
        (None, Some(workflow)) => child(queue, "workflows").insert(workflow, run.into()),
        (None, None) => None,
    };
    let stamp = if is_new { "createdAt" } else { "updatedAt" };
    data.insert(stamp.into(), now.into());
    let db = &req.cms.db;
    if is_new {
        let create = CreateGlobal::new(STATS, data).returning(false);
        db.create_global(&context(req), create).await?;
    } else {
        let update = UpdateGlobal::new(STATS, data).returning(false);
        db.update_global(&context(req), update).await?;
    }
    Ok(())
}

pub(super) fn has_schedules(jobs: &Jobs) -> bool {
    jobs.tasks.iter().any(|task| !task.schedule.is_empty())
        || jobs
            .workflows
            .iter()
            .any(|workflow| !workflow.schedule.is_empty())
}

fn scheduled(jobs: &Jobs) -> Vec<Queueable> {
    let tasks = jobs.tasks.iter().flat_map(|task| {
        let queueable =
            |schedule: &_| Queueable::new(Clone::clone(schedule)).task_config(task.clone());
        task.schedule.iter().map(queueable)
    });
    let workflows = jobs.workflows.iter().flat_map(|workflow| {
        let queueable =
            |schedule: &_| Queueable::new(Clone::clone(schedule)).workflow_config(workflow.clone());
        workflow.schedule.iter().map(queueable)
    });
    tasks.chain(workflows).collect()
}

fn last_run(stats: Option<&Document>, queueable: &Queueable) -> Option<i64> {
    let queues = stats?.get("stats")?.get("scheduledRuns")?.get("queues")?;
    let queue = queues.get(&queueable.schedule_config.queue)?;
    let run = match slugs(queueable) {
        (Some(task), _) => queue.get("tasks")?.get(task)?,
        (None, workflow) => queue.get("workflows")?.get(workflow?)?,
    };
    parse_date(run.get("lastScheduledRun")?.as_str()?)
}

pub(super) async fn handle_schedules(
    jobs: Arc<JobQueue>,
    req: &Req,
    args: HandleSchedules,
) -> Result<HandledSchedules> {
    reject_write_in_validation(req)?;
    let mut handled = HandledSchedules::default();
    let config = &req.cms.config.jobs;
    if !has_schedules(config) {
        return Ok(handled);
    }
    let stats = find_stats(req).await?;
    let queue = args.queue.as_deref().unwrap_or(DEFAULT_QUEUE);
    let mut queueables = Vec::new();
    for mut queueable in scheduled(config) {
        if !args.all_queues && queueable.schedule_config.queue != queue {
            continue;
        }
        let cron = cron::parse(&queueable.schedule_config.cron)?;
        let last = last_run(stats.as_ref(), &queueable).unwrap_or_else(|| jobs.now());
        if let Some(next) = cron::next_run(&cron, last) {
            queueable.wait_until = Some(js_date_string(next));
            queueables.push(queueable);
        }
    }
    let stats = stats.map(Value::from);
    for queueable in queueables {
        let value = serde_json::to_value(&queueable)?;
        let list = match schedule(&jobs, req, queueable, stats.clone()).await? {
            ScheduleOutcome::Error(_) => &mut handled.errored,
            ScheduleOutcome::Success(_) => &mut handled.queued,
            ScheduleOutcome::Skipped => &mut handled.skipped,
        };
        list.push(value);
    }
    Ok(handled)
}

async fn schedule(
    jobs: &Arc<JobQueue>,
    req: &Req,
    queueable: Queueable,
    job_stats: Option<Value>,
) -> Result<ScheduleOutcome> {
    let hooks = queueable.schedule_config.hooks.clone();
    let allows_one = Arc::new(AtomicBool::new(false));
    let default_before_schedule = {
        let allows_one = allows_one.clone();
        Function::new(move |args: BeforeScheduleArgs| {
            let allows_one = allows_one.clone();
            async move {
                let decision = before_schedule(args).await?;
                allows_one.store(decision.should_schedule, Ordering::Relaxed);
                Ok::<_, Error>(decision)
            }
        })
    };
    let decide = hooks.before_schedule;
    let decide = decide.unwrap_or_else(|| default_before_schedule.clone());
    let default_after_schedule = {
        let jobs = jobs.clone();
        Function::new(move |args: AfterScheduleArgs| after_schedule(jobs.clone(), args))
    };
    let finish = hooks.after_schedule;
    let finish = finish.unwrap_or_else(|| default_after_schedule.clone());
    let args = BeforeScheduleArgs {
        default_before_schedule,
        req: req.clone(),
        queueable: queueable.clone(),
        job_stats: job_stats.clone(),
    };
    let after = |outcome: &ScheduleOutcome| {
        finish.call(AfterScheduleArgs {
            default_after_schedule: default_after_schedule.clone(),
            req: req.clone(),
            queueable: queueable.clone(),
            job_stats: job_stats.clone(),
            outcome: outcome.clone(),
        })
    };
    let deciding = async {
        let decision = decide.call(args).await?;
        let outcome = if decision.should_schedule {
            let (task, workflow) = slugs(&queueable);
            let mut job = QueueJob::new()
                .input(decision.input.unwrap_or_default())
                .meta(document! { "scheduled": true })
                .override_access(true)
                .queue(&*queueable.schedule_config.queue);
            job.task = task;
            job.workflow = workflow;
            job.wait_until = decision.wait_until;
            let job = queue(req, job).await?;
            if allows_one.load(Ordering::Relaxed) && !is_only_job(req, &queueable, &job).await? {
                ScheduleOutcome::Skipped
            } else {
                ScheduleOutcome::Success(job)
            }
        } else {
            ScheduleOutcome::Skipped
        };
        after(&outcome).await?;
        Ok(outcome)
    };
    match deciding.await {
        Ok(outcome) => Ok(outcome),
        Err(error) => {
            let outcome = ScheduleOutcome::Error(Arc::new(error));
            after(&outcome).await?;
            Ok(outcome)
        }
    }
}
