mod auto_run;
mod cron;
mod endpoints;
mod errors;
mod publish;
mod queue;
mod run;
mod runner;
mod schedules;
mod status;
mod steps;

use std::{sync::Arc, time::SystemTime};

use async_trait::async_trait;
use cargohold_contracts::{
    CancelJobs, Document, HandleSchedules, HandledSchedules, JobOperations, QueueJob, Req, Result,
    RunJobs, RunJobsResult, SyncFunction, Value,
    db::{DbContext, UpdateJobs},
    js_date_string,
};
use cargohold_hooks::reject_write_in_validation;

pub use auto_run::{Tick, auto_run, on_schedule};
pub use endpoints::job_endpoints;
pub use publish::publish_scheduled;
pub use schedules::{RunnableJobs, count_runnable_or_active_jobs};
pub use status::read_job;
pub use steps::{Step, steps};

const JOBS: &str = "payload-jobs";
const STATS: &str = "payload-jobs-stats";
const DEFAULT_QUEUE: &str = "default";

#[derive(Clone, Debug, Default)]
pub struct JobQueue {
    clock: Option<SyncFunction<(), i64>>,
}

impl JobQueue {
    pub fn with_clock(clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        Self {
            clock: Some(SyncFunction::new(move |()| clock())),
        }
    }

    fn now(&self) -> i64 {
        if let Some(clock) = &self.clock {
            return clock.call(());
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        i64::try_from(now.unwrap_or_default().as_millis()).unwrap_or(i64::MAX)
    }

    fn iso_now(&self) -> String {
        js_date_string(self.now())
    }

    async fn update_jobs(&self, req: &Req, mut update: UpdateJobs) -> Result<Vec<Document>> {
        reject_write_in_validation(req)?;
        let data = &mut update.data;
        if data.get("processingUntil") == Some(&Value::Null) {
            data.insert("processingToken".into(), Value::Null);
        }
        if !data.contains_key("updatedAt") {
            data.insert("updatedAt".into(), self.iso_now().into());
        }
        let req = req.with(|parts| parts.transaction = None);
        let db = req.cms.db.clone();
        let updated = if db.name() == "mongoose" {
            db.update_jobs(&context(&req), update).await?
        } else {
            req.transaction(async |req| db.update_jobs(&context(&req), update).await)
                .await?
        };
        let mut jobs = updated.unwrap_or_default();
        jobs.iter_mut().for_each(read_job);
        Ok(jobs)
    }
}

fn context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

#[derive(Clone, Copy, Debug)]
struct Silent {
    error: bool,
    info: bool,
}

impl Silent {
    fn new(silent: Option<&Value>) -> Self {
        let is_set = |name: &str| match silent {
            Some(Value::Object(silent)) => silent.get(name) == Some(&Value::Bool(true)),
            silent => silent == Some(&Value::Bool(true)),
        };
        Self {
            error: is_set("error"),
            info: is_set("info"),
        }
    }
}

#[async_trait]
impl JobOperations for JobQueue {
    async fn queue(&self, req: Req, args: QueueJob) -> Result<Document> {
        queue::queue(&req, args).await
    }

    async fn run(&self, req: Req, args: RunJobs) -> Result<RunJobsResult> {
        run::run(self, req, args).await
    }

    async fn cancel(&self, req: Req, args: CancelJobs) -> Result<()> {
        queue::cancel(self, &req, args).await
    }

    async fn handle_schedules(&self, req: Req, args: HandleSchedules) -> Result<HandledSchedules> {
        schedules::handle_schedules(Arc::new(self.clone()), &req, args).await
    }
}
