use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cargohold_contracts::{
    BackoffKind, Document, DocumentExt, Error, Function, Id, Req, Result, Retries, RunTask,
    ShouldRestore, Task, TaskArgs, TaskCallbackArgs, TaskOutput, TaskReference, TaskRunner, Value,
    Where, Workflow, WorkflowArgs, db::UpdateJobs, document, field, js_date_string,
};
use cargohold_fields::parse_date;

use super::{
    JobQueue, Silent,
    errors::{TaskFailure, aborted, ends_run, error_json},
    read_job,
    status::is_complete,
};

const LAST_DATE: i64 = 8_640_000_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Success,
    Error,
    ReachedMaxRetries,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Error => "error",
            Self::ReachedMaxRetries => "error-reached-max-retries",
        }
    }
}

pub(super) struct Runner {
    pub id: Id,
    pub jobs: JobQueue,
    pub req: Req,
    pub silent: Silent,
    pub workflow: Workflow,
    job: Mutex<Document>,
}

fn tried(status: &Document) -> i64 {
    status
        .get("totalTried")
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

fn text<'a>(job: &'a Document, name: &str) -> Option<&'a str> {
    job.text(name).filter(|text| !text.is_empty())
}

pub(super) fn label(job: &Document) -> String {
    match text(job, "workflowSlug") {
        Some(workflow) => workflow.into(),
        None => format!("Task: {}", text(job, "taskSlug").unwrap_or_default()),
    }
}

fn wait_until(now: i64, retries: &Retries, tried: i64) -> i64 {
    let Some(backoff) = &retries.backoff else {
        return now;
    };
    let delay = backoff.delay.unwrap_or(0);
    let factor = match backoff.kind {
        BackoffKind::Fixed => 1,
        BackoffKind::Exponential => 2i64.saturating_pow(u32::try_from(tried).unwrap_or(0)),
    };
    now.saturating_add(delay.saturating_mul(factor))
        .min(LAST_DATE)
}

async fn isolated<T: Send + 'static>(
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    match tokio::spawn(work).await {
        Ok(result) => result,
        Err(_) => Err(Error::internal("The handler panicked")),
    }
}

impl Runner {
    pub fn new(
        jobs: JobQueue,
        req: Req,
        silent: Silent,
        workflow: Workflow,
        job: Document,
    ) -> Self {
        Self {
            id: job.id().unwrap_or_default(),
            jobs,
            req,
            silent,
            workflow,
            job: Mutex::new(job),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Document> {
        self.job.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn job(&self) -> Document {
        self.lock().clone()
    }

    pub async fn update(&self, data: Document) -> Result<()> {
        let id = self.id.to_string();
        let Some(token) = text(&self.job(), "processingToken").map(String::from) else {
            return Err(aborted(&id));
        };
        let cancels = |data: &Document| data.at("error.cancelled") == Some(&true.into());
        let is_cancelling = cancels(&data);
        let buffer = self.req.cms.config.jobs.processing_lease.safety_buffer;
        let update = UpdateJobs::new(data).limit(1).filter(Where::all_of([
            field("id").equals(self.id.clone()),
            field("processingToken").equals(token),
            field("processingUntil").greater_than(js_date_string(self.jobs.now() + buffer)),
        ]));
        let updated = self.jobs.update_jobs(&self.req, update).await?;
        let Some(mut updated) = updated.into_iter().next() else {
            return Err(aborted(&id));
        };
        let was_cancelled = cancels(&updated);
        let new_log = updated.shift_remove("log");
        let mut job = self.lock();
        job.extend(updated);
        let log = job.entry("log").or_insert_with(|| Value::Array(Vec::new()));
        if let (Some(log), Some(Value::Array(entries))) = (log.as_array_mut(), new_log) {
            for entry in entries {
                if !log.iter().any(|known| known["id"] == entry["id"]) {
                    log.push(entry);
                }
            }
        }
        read_job(&mut job);
        if was_cancelled && !is_cancelling {
            return Err(Error::job_cancelled(format!("Job {id} was cancelled")));
        }
        Ok(())
    }

    fn tasks(self: &Arc<Self>, parent: Option<Value>) -> TaskRunner {
        let runner = self.clone();
        let job = self.clone();
        TaskRunner::new(
            move |task: RunTask| {
                let runner = runner.clone();
                let parent = parent.clone();
                async move { runner.run_task(task, parent).await }
            },
            move |()| Arc::new(job.job()),
        )
    }

    async fn run_task(self: Arc<Self>, run: RunTask, parent: Option<Value>) -> Result<TaskOutput> {
        let executed_at = self.jobs.iso_now();
        let workflow = text(&self.job(), "workflowSlug")
            .unwrap_or("undefined")
            .to_string();
        let (slug, task, handler): (String, Option<Task>, Option<Function<TaskArgs, TaskOutput>>) =
            match run.task {
                TaskReference::Inline(handler) => ("inline".into(), None, Some(handler)),
                TaskReference::Slug(slug) => {
                    let mut tasks = self.req.cms.config.jobs.tasks.iter();
                    let Some(task) = tasks.find(|task| task.slug == slug).cloned() else {
                        let message = format!("Task {slug} not found in workflow {workflow}");
                        return Err(Error::internal(message));
                    };
                    let handler = task.handler.clone();
                    (slug, Some(task), handler)
                }
            };
        let configured = task.as_ref().and_then(|task| task.retries.clone());
        let configured = configured.unwrap_or_default();
        let wanted = run.retries.unwrap_or_default();
        let retries = Retries {
            attempts: wanted.attempts.or(configured.attempts),
            backoff: wanted.backoff.or(configured.backoff),
            should_restore: wanted.should_restore.or(configured.should_restore),
        };
        let status = {
            let job = self.lock();
            let ids = job.get("taskStatus").and_then(|status| status.get(&slug));
            let status = ids.and_then(|ids| ids.get(&run.id));
            status.and_then(Value::as_object).cloned()
        };
        let callback = |status: &Option<Document>| TaskCallbackArgs {
            input: Some(run.input.clone()),
            job: Arc::new(self.job()),
            req: self.req.clone(),
            task_status: status.clone(),
        };
        if let Some(status) = status.as_ref().filter(|status| is_complete(status)) {
            let should_restore = match &retries.should_restore {
                None => true,
                Some(ShouldRestore::Always(should_restore)) => *should_restore,
                Some(ShouldRestore::Function(decide)) => {
                    decide.call(callback(&Some(status.clone()))).await?
                }
            };
            if should_restore {
                let output = status.get("output").and_then(Value::as_object);
                return Ok(output.cloned().unwrap_or_default());
            }
        }
        let own = document! { "taskID": run.id.clone(), "taskSlug": slug.clone() };
        let output = match &handler {
            Some(handler) => {
                isolated(handler.call(TaskArgs {
                    input: run.input.clone(),
                    job: Arc::new(self.job()),
                    req: self.req.clone(),
                    tasks: self.tasks(Some(own.into())),
                }))
                .await
            }
            None => Err(Error::internal(match &task {
                None => format!(
                    "Inline task with ID {} does not have a valid handler.",
                    run.id
                ),
                Some(_) => format!(
                    "Task with slug {slug} in workflow {workflow} does not have a valid handler."
                ),
            })),
        };
        let output = match output {
            Ok(output) => output,
            Err(error) if ends_run(&error) => return Err(error),
            Err(error) => {
                let message = match error.message.as_str() {
                    "" => "Task handler threw an error",
                    message => message,
                };
                return Err(TaskFailure {
                    message: message.into(),
                    executed_at,
                    id: run.id,
                    input: Some(run.input),
                    parent,
                    retries,
                    slug,
                    status,
                }
                .into());
            }
        };
        if let Some(on_success) = task.as_ref().and_then(|task| task.on_success.as_ref()) {
            on_success.call(callback(&status)).await?;
        }
        let mut entry = document! {
            "id": object_id()?,
            "completedAt": self.jobs.iso_now(),
            "executedAt": executed_at,
            "input": run.input,
            "output": output.clone(),
            "state": "succeeded",
            "taskID": run.id,
            "taskSlug": slug,
        };
        if let Some(parent) = parent {
            entry.insert("parent".into(), parent);
        }
        self.update(document! { "log": { "$push": entry }, "updatedAt": Value::Null })
            .await?;
        Ok(output)
    }

    pub async fn run(self: &Arc<Self>) -> Result<Outcome> {
        let Some(handler) = &self.workflow.handler else {
            let message = format!("Job type {} has no handler.", label(&self.job()));
            return self.give_up(&message).await;
        };
        let args = WorkflowArgs {
            job: Arc::new(self.job()),
            req: self.req.clone(),
            tasks: self.tasks(None),
        };
        match isolated(handler.call(args)).await {
            Err(error) if ends_run(&error) => Err(error),
            Err(error) => match TaskFailure::of(&error) {
                Some(failure) => self.task_failed(failure).await,
                None => self.workflow_failed(&error).await,
            },
            Ok(()) => {
                self.update(document! {
                    "completedAt": self.jobs.iso_now(),
                    "processingUntil": Value::Null,
                    "totalTried": tried(&self.job()) + 1,
                })
                .await?;
                Ok(Outcome::Success)
            }
        }
    }

    pub async fn give_up(&self, message: &str) -> Result<Outcome> {
        let job = self.job();
        if !self.silent.error {
            tracing::error!(
                "Error running job {} id: {} - {message}",
                label(&job),
                self.id
            );
        }
        self.update(document! {
            "error": { "message": message },
            "hasError": true,
            "processingUntil": Value::Null,
            "totalTried": tried(&job) + 1,
        })
        .await?;
        Ok(Outcome::ReachedMaxRetries)
    }

    pub async fn cancelled(&self, message: &str) -> Result<Outcome> {
        let job = self.job();
        let is_set = |name| job.get(name).is_some_and(|value| !value.is_null());
        let is_stored = job.at("error.cancelled") == Some(&true.into())
            && job.get("hasError") == Some(&true.into())
            && !["processingUntil", "completedAt", "waitUntil"]
                .into_iter()
                .any(is_set);
        if !is_stored {
            self.update(document! {
                "completedAt": Value::Null,
                "error": { "cancelled": true, "message": message },
                "hasError": true,
                "processingUntil": Value::Null,
                "waitUntil": Value::Null,
            })
            .await?;
        }
        Ok(Outcome::ReachedMaxRetries)
    }

    async fn task_failed(&self, failure: &TaskFailure) -> Result<Outcome> {
        let config = &self.req.cms.config.jobs;
        let task = config.tasks.iter().find(|task| task.slug == failure.slug);
        if let Some(on_fail) = task.and_then(|task| task.on_fail.as_ref()) {
            on_fail
                .call(TaskCallbackArgs {
                    input: failure.input.clone(),
                    job: Arc::new(self.job()),
                    req: self.req.clone(),
                    task_status: failure.status.clone(),
                })
                .await?;
        }
        let error = error_json(&failure.message);
        let now = self.jobs.now();
        let mut entry = document! {
            "id": object_id()?,
            "completedAt": js_date_string(now),
            "error": error.clone(),
            "executedAt": failure.executed_at.clone(),
            "input": failure.input.clone().unwrap_or_default(),
            "output": {},
            "state": "failed",
            "taskID": failure.id.clone(),
            "taskSlug": failure.slug.clone(),
        };
        if let Some(parent) = &failure.parent {
            entry.insert("parent".into(), parent.clone());
        }
        let job = self.job();
        let task_tried = failure.status.as_ref().map_or(0, tried);
        let is_complete = failure.status.as_ref().is_some_and(is_complete);
        let of_workflow = self.workflow.retries.as_ref();
        let max_retries = failure
            .retries
            .attempts
            .or(of_workflow.and_then(|retries| retries.attempts))
            .unwrap_or(0);
        let mut wait = self.waiting(now);
        let has_tried_enough = !is_complete && task_tried >= max_retries;
        let mut max_workflow_retries = None;
        let mut is_final = true;
        if !has_tried_enough {
            wait = wait.max(Some(wait_until(now, &failure.retries, task_tried)));
            let workflow = self.workflow_retry(now);
            is_final = workflow.is_none();
            wait = wait.max(workflow.flatten());
            max_workflow_retries = of_workflow.and_then(|retries| retries.attempts);
        }
        if !self.silent.error {
            let id = &failure.id;
            let message = &failure.message;
            let attempt = tried(&job) + 1;
            if has_tried_enough {
                tracing::error!(
                    "Error running task {id}. Attempt {attempt} - max retries reached: {message}"
                );
            } else {
                let max = max_workflow_retries.map(|max| format!("/{}", max + 1));
                let max = max.unwrap_or_default();
                tracing::error!("Error running task {id}. Attempt {attempt}{max}: {message}");
            }
        }
        let mut data = document! {
            "hasError": is_final,
            "log": { "$push": entry },
            "processingUntil": Value::Null,
            "totalTried": tried(&job) + 1,
        };
        if is_final {
            data.insert("error".into(), error);
        }
        self.fail(data, wait, is_final).await
    }

    async fn workflow_failed(&self, error: &Error) -> Result<Outcome> {
        let now = self.jobs.now();
        let job = self.job();
        let retry = match self.workflow.retries {
            Some(_) => self.workflow_retry(now),
            None => None,
        };
        let is_final = retry.is_none();
        let wait = self.waiting(now).max(retry.flatten());
        if !self.silent.error {
            let max = self
                .workflow
                .retries
                .as_ref()
                .and_then(|retries| retries.attempts);
            let max = max.map(|max| format!("/{}", max + 1)).unwrap_or_default();
            tracing::error!(
                "Error running job {} id: {} attempt {}{max}: {}",
                label(&job),
                self.id,
                tried(&job) + 1,
                error.message
            );
        }
        let data = document! {
            "error": error_json(&error.message),
            "hasError": is_final,
            "processingUntil": Value::Null,
            "totalTried": tried(&job) + 1,
        };
        self.fail(data, wait, is_final).await
    }

    async fn fail(&self, mut data: Document, wait: Option<i64>, is_final: bool) -> Result<Outcome> {
        if let Some(wait) = wait {
            data.insert("waitUntil".into(), js_date_string(wait).into());
        }
        self.update(data).await?;
        Ok(match is_final {
            true => Outcome::ReachedMaxRetries,
            false => Outcome::Error,
        })
    }

    fn waiting(&self, now: i64) -> Option<i64> {
        let job = self.lock();
        let wait = text(&job, "waitUntil").and_then(parse_date);
        wait.filter(|wait| *wait >= now)
    }

    fn workflow_retry(&self, now: i64) -> Option<Option<i64>> {
        let tried = tried(&self.lock());
        match &self.workflow.retries {
            None => Some(None),
            Some(retries) if retries.attempts.is_some_and(|max| tried >= max) => None,
            Some(retries) => Some(Some(wait_until(now, retries, tried))),
        }
    }
}

fn object_id() -> Result<String> {
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(|error| Error::internal(error.to_string()))?;
    let seconds = jiff::Timestamp::now().as_second();
    Ok(format!("{seconds:08x}{:016x}", u64::from_ne_bytes(random)))
}
