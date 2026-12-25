use std::{fmt, sync::Arc};

use cargohold_contracts::{
    Document, Error, Function, IntoFunction, Result, Retries, RunTask, SyncFunction, TaskArgs,
    TaskOutput, TaskReference, Value, WorkflowArgs,
};
use tokio::task::JoinSet;

use super::{errors::ends_run, status::is_complete};

#[derive(Clone)]
pub struct Step {
    completes_job: bool,
    condition: Option<SyncFunction<Arc<Document>, bool>>,
    id: String,
    input: Option<SyncFunction<Arc<Document>, Document>>,
    retries: Option<Retries>,
    task: TaskReference,
}

impl fmt::Debug for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Step({}, {})", self.slug(), self.id)
    }
}

impl Step {
    fn new(id: impl Into<String>, task: TaskReference) -> Self {
        Self {
            completes_job: false,
            condition: None,
            id: id.into(),
            input: None,
            retries: None,
            task,
        }
    }

    pub fn task(slug: impl Into<String>, id: impl Into<String>) -> Self {
        Self::new(id, TaskReference::Slug(slug.into()))
    }

    pub fn inline<M>(
        id: impl Into<String>,
        task: impl IntoFunction<TaskArgs, TaskOutput, M>,
    ) -> Self {
        Self::new(id, TaskReference::Inline(task.into_function()))
    }

    pub fn completes_job(mut self, completes_job: bool) -> Self {
        self.completes_job = completes_job;
        self
    }

    pub fn condition(
        mut self,
        condition: impl Fn(Arc<Document>) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.condition = Some(SyncFunction::new(condition));
        self
    }

    pub fn input(
        mut self,
        input: impl Fn(Arc<Document>) -> Document + Send + Sync + 'static,
    ) -> Self {
        self.input = Some(SyncFunction::new(input));
        self
    }

    pub fn retries(mut self, retries: impl Into<Retries>) -> Self {
        self.retries = Some(retries.into());
        self
    }

    fn slug(&self) -> &str {
        match &self.task {
            TaskReference::Slug(slug) => slug,
            TaskReference::Inline(_) => "inline",
        }
    }

    fn is_done(&self, job: &Document) -> bool {
        let status = job
            .get("taskStatus")
            .and_then(|slugs| slugs.get(self.slug()));
        let status = status.and_then(|ids| ids.get(&self.id));
        status.and_then(Value::as_object).is_some_and(is_complete)
    }
}

pub fn steps(steps: impl IntoIterator<Item = Step>) -> Function<WorkflowArgs, ()> {
    let steps: Arc<[Step]> = steps.into_iter().collect();
    Function::new(move |args: WorkflowArgs| {
        let steps = steps.clone();
        async move { run(&steps, args).await }
    })
}

async fn run(steps: &[Step], args: WorkflowArgs) -> Result<()> {
    loop {
        let job = args.tasks.job();
        let can_run = |step: &&Step| {
            let condition = step.condition.as_ref();
            !step.is_done(&job) && condition.is_none_or(|condition| condition.call(job.clone()))
        };
        let mut running = JoinSet::new();
        for step in steps.iter().filter(can_run) {
            let input = step.input.as_ref().map(|input| input.call(job.clone()));
            running.spawn(args.tasks.start(RunTask {
                id: step.id.clone(),
                input: input.unwrap_or_default(),
                retries: step.retries.clone(),
                task: step.task.clone(),
            }));
        }
        let has_run = !running.is_empty();
        let mut failed: Option<Error> = None;
        for result in running.join_all().await {
            if let Err(error) = result
                && failed.as_ref().is_none_or(|failed| !ends_run(failed))
                && (failed.is_none() || ends_run(&error))
            {
                failed = Some(error);
            }
        }
        if let Some(mut error) = failed {
            error.source = None;
            return Err(error);
        }
        let job = args.tasks.job();
        if steps
            .iter()
            .any(|step| step.completes_job && step.is_done(&job))
        {
            return Ok(());
        }
        if !has_run {
            return Err(Error::internal(
                "No step of the workflow can run, and no finished step completes the job",
            ));
        }
    }
}
