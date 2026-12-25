use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    BoxFuture, Cms, Collection, Document, Error, Field, Function, IntoFunction, Req, Result,
    RunJobs, Sort, SyncFunction, Value, function::outputs, macros::model,
};

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Jobs {
        access: JobAccess,
        auto_run: Option<AutoRun>,
        delete_job_on_complete: bool = true,
        jobs_collection_overrides: fn(Collection) -> Collection,
        processing_lease: ProcessingLease,
        processing_order: Option<ProcessingOrder>,
        should_auto_run: async fn(Cms) -> bool,
        tasks: Vec<Task>,
        workflows: Vec<Workflow>,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct JobAccess {
        cancel: async fn(Req) -> bool,
        queue: async fn(Req) -> bool,
        run: async fn(Req) -> bool,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProcessingLease {
    pub duration: i64,
    pub safety_buffer: i64,
}

impl Default for ProcessingLease {
    fn default() -> Self {
        Self {
            duration: 20 * 60 * 1000,
            safety_buffer: 30 * 1000,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AutoRun {
    Crons(Vec<AutoRunCron>),
    Function(Function<Cms, Vec<AutoRunCron>>),
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct AutoRunCron {
        all_queues: bool,
        cron: Option<String>,
        disable_scheduling: bool,
        limit: Option<i64>,
        queue: Option<String>,
        silent: Option<Value>,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ProcessingOrder {
    Sort(Sort),
    Queues {
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<Sort>,
        queues: indexmap::IndexMap<String, Sort>,
    },
    Function(Function<RunJobs, Sort>),
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Task(slug: String) {
        concurrency: Option<Concurrency>,
        #[serde(deserialize_with = "crate::data::handler")]
        handler: async fn(TaskArgs) -> TaskOutput,
        input_schema: Vec<Field>,
        interface_name: Option<String>,
        label: Option<String>,
        on_fail: async fn(TaskCallbackArgs) -> (),
        on_success: async fn(TaskCallbackArgs) -> (),
        output_schema: Vec<Field>,
        retries: Option<Retries>,
        schedule: Vec<Schedule>,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Workflow(slug: String) {
        concurrency: Option<Concurrency>,
        #[serde(deserialize_with = "crate::data::handler")]
        handler: async fn(WorkflowArgs) -> (),
        input_schema: Vec<Field>,
        interface_name: Option<String>,
        label: Option<String>,
        queue: Option<String>,
        retries: Option<Retries>,
        schedule: Vec<Schedule>,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Concurrency {
    pub exclusive: bool,
    pub key: SyncFunction<ConcurrencyArgs, String>,
    pub supersedes: bool,
}

impl Concurrency {
    pub fn new(key: impl Fn(ConcurrencyArgs) -> String + Send + Sync + 'static) -> Self {
        Self {
            exclusive: true,
            key: SyncFunction::new(key),
            supersedes: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ConcurrencyArgs {
    pub input: Document,
    pub queue: String,
}

model! {
    #[derive(Clone, Debug, Serialize)]
    pub struct Retries {
        attempts: Option<i64>,
        backoff: Option<Backoff>,
        should_restore: Option<ShouldRestore>,
    }
}

impl From<i64> for Retries {
    fn from(attempts: i64) -> Self {
        Self::new().attempts(attempts)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backoff {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay: Option<i64>,
    #[serde(rename = "type")]
    pub kind: BackoffKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackoffKind {
    Exponential,
    Fixed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ShouldRestore {
    Always(bool),
    Function(Function<TaskCallbackArgs, bool>),
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Schedule(cron: String, queue: String) {
        hooks: ScheduleHooks,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ScheduleHooks on Schedule.hooks {
        after_schedule: async fn(AfterScheduleArgs) -> (),
        before_schedule: async fn(BeforeScheduleArgs) -> ScheduleDecision,
    }
}

model! {
    #[derive(Clone, Debug, Serialize)]
    pub struct Queueable(schedule_config: Schedule) {
        task_config: Option<Task>,
        wait_until: Option<String>,
        workflow_config: Option<Workflow>,
    }
}

#[derive(Clone, Debug)]
pub struct BeforeScheduleArgs {
    pub default_before_schedule: Function<BeforeScheduleArgs, ScheduleDecision>,
    pub req: Req,
    pub queueable: Queueable,
    pub job_stats: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct AfterScheduleArgs {
    pub default_after_schedule: Function<AfterScheduleArgs, ()>,
    pub req: Req,
    pub queueable: Queueable,
    pub job_stats: Option<Value>,
    pub outcome: ScheduleOutcome,
}

#[derive(Clone, Debug)]
pub enum ScheduleOutcome {
    Error(Arc<Error>),
    Success(Document),
    Skipped,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScheduleDecision {
    pub input: Option<Document>,
    pub should_schedule: bool,
    pub wait_until: Option<String>,
}

pub type TaskOutput = Document;

#[derive(Clone, Debug)]
pub struct TaskArgs {
    pub input: Document,
    pub job: Arc<Document>,
    pub req: Req,
    pub tasks: TaskRunner,
}

#[derive(Clone, Debug)]
pub struct WorkflowArgs {
    pub job: Arc<Document>,
    pub req: Req,
    pub tasks: TaskRunner,
}

#[derive(Clone, Debug)]
pub struct TaskCallbackArgs {
    pub input: Option<Document>,
    pub job: Arc<Document>,
    pub req: Req,
    pub task_status: Option<Document>,
}

#[derive(Clone, Debug)]
pub struct TaskRunner {
    run: Function<RunTask, TaskOutput>,
    job: SyncFunction<(), Arc<Document>>,
}

#[derive(Clone, Debug)]
pub struct RunTask {
    pub id: String,
    pub input: Document,
    pub retries: Option<Retries>,
    pub task: TaskReference,
}

#[derive(Clone, Debug)]
pub enum TaskReference {
    Slug(String),
    Inline(Function<TaskArgs, TaskOutput>),
}

impl TaskRunner {
    pub fn new<M>(
        run: impl IntoFunction<RunTask, TaskOutput, M>,
        job: impl Fn(()) -> Arc<Document> + Send + Sync + 'static,
    ) -> Self {
        Self {
            run: run.into_function(),
            job: SyncFunction::new(job),
        }
    }

    pub fn job(&self) -> Arc<Document> {
        self.job.call(())
    }

    pub fn run(
        &self,
        slug: impl Into<String>,
        id: impl Into<String>,
        input: Document,
    ) -> BoxFuture<'static, Result<TaskOutput>> {
        self.start(RunTask {
            id: id.into(),
            input,
            retries: None,
            task: TaskReference::Slug(slug.into()),
        })
    }

    pub fn inline<M>(
        &self,
        id: impl Into<String>,
        input: Document,
        task: impl IntoFunction<TaskArgs, TaskOutput, M>,
    ) -> BoxFuture<'static, Result<TaskOutput>> {
        self.start(RunTask {
            id: id.into(),
            input,
            retries: None,
            task: TaskReference::Inline(task.into_function()),
        })
    }

    pub fn start(&self, task: RunTask) -> BoxFuture<'static, Result<TaskOutput>> {
        self.run.call(task)
    }
}

outputs! {
    Document => Document: |output| output;
    () => Document: |()| Document::new();
    ScheduleDecision => ScheduleDecision: |decision| decision;
    Vec<AutoRunCron> => Vec<AutoRunCron>: |crons| crons;
    Sort => Sort: |sort| sort;
}
