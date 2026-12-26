use std::{sync::Arc, time::Duration};

use cargohold_contracts::{
    AutoRun, AutoRunCron, Cms, HandleSchedules, RequestOptions, Result, RunJobs,
};
use croner::Cron;

use super::{JobQueue, cron, schedules::has_schedules};

#[derive(Clone, Debug)]
pub struct Tick {
    pub cms: Cms,
    pub run: bool,
    pub schedule: bool,
}

impl Tick {
    pub fn new(cms: Cms) -> Self {
        Self {
            cms,
            run: true,
            schedule: true,
        }
    }
}

pub async fn auto_run(
    cms: &Cms,
    auto_run: &AutoRun,
    tick: impl Fn() -> Tick + Send + Sync + 'static,
) -> Result<()> {
    let crons = match auto_run {
        AutoRun::Crons(crons) => crons.clone(),
        AutoRun::Function(crons) => crons.call(cms.clone()).await?,
    };
    let tick = Arc::new(tick);
    for options in crons {
        let cron = cron::parse(options.cron.as_deref().unwrap_or("* * * * *"))?;
        let tick = tick.clone();
        tokio::spawn(async move {
            repeat(&cron, || async {
                if let Err(error) = run(tick(), &options).await {
                    tracing::error!("Error in job queue cron job handler: {error}");
                }
            })
            .await;
        });
    }
    Ok(())
}

pub async fn on_schedule<F: Future<Output = ()>>(
    pattern: &str,
    run: impl FnMut() -> F,
) -> Result<()> {
    repeat(&cron::parse(pattern)?, run).await;
    Ok(())
}

async fn repeat<F: Future<Output = ()>>(cron: &Cron, mut run: impl FnMut() -> F) {
    let mut last = JobQueue::default().now();
    while let Some(next) = cron::next_run(cron, last) {
        let wait = next.saturating_sub(JobQueue::default().now());
        tokio::time::sleep(Duration::from_millis(u64::try_from(wait).unwrap_or(0))).await;
        run().await;
        last = JobQueue::default().now().max(next);
    }
}

async fn run(tick: Tick, options: &AutoRunCron) -> Result<()> {
    let Tick { cms, run, schedule } = tick;
    let config = &cms.config.jobs;
    let jobs = &cms.operations.jobs;
    let req = || cms.request(RequestOptions::default());
    if schedule && !options.disable_scheduling && has_schedules(config) {
        let mut args = HandleSchedules::new().all_queues(options.all_queues);
        args.queue.clone_from(&options.queue);
        jobs.handle_schedules(req(), args).await?;
    }
    if !run {
        return Ok(());
    }
    if let Some(should_run) = &config.should_auto_run
        && !should_run.call(cms.clone()).await?
    {
        return Ok(());
    }
    let mut args = RunJobs::new()
        .all_queues(options.all_queues)
        .limit(options.limit.unwrap_or(10))
        .override_access(true);
    args.queue.clone_from(&options.queue);
    args.silent.clone_from(&options.silent);
    jobs.run(req(), args).await?;
    Ok(())
}
