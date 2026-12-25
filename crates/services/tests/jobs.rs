use std::{
    pin::pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, AtomicUsize, Ordering},
    },
};

use async_trait::async_trait;
use cargohold::{
    AfterScheduleArgs, AutoRun, AutoRunCron, Backoff, BackoffKind, BeforeScheduleArgs, CancelJobs,
    Cms, CmsParts, Concurrency, Config, Document, DocumentExt, Error, HandleSchedules, Id, IdType,
    Jobs, LocalApi, Memory, Operations, Page, QueueJob, RequestOptions, Result, Retries, RunJobs,
    RunJobsResult, Schedule, ShouldRestore, Task, TaskArgs, TaskCallbackArgs, TotalDocs, Value,
    Workflow, WorkflowArgs,
    db::{self, Count, Database, DbContext, DeleteMany, Find, TransactionId, UpdateJobs},
    document, field, js_date_string, json, start,
};
use cargohold_services::{JobQueue, Step, Tick, auto_run, job_endpoints, on_schedule, steps};
use tokio::task::JoinSet;

const START: i64 = 1_767_225_600_000;

type Clock = Arc<AtomicI64>;

#[derive(Clone)]
struct Server {
    cms: Cms,
    clock: Clock,
}

fn run<F: Future<Output = ()>>(jobs: Jobs, test: impl FnOnce(Server) -> F) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async { test(server(jobs).await).await });
}

async fn server(jobs: Jobs) -> Server {
    let config = Config::new("secret", Memory).jobs(jobs);
    let cms = start(config).await.unwrap();
    let clock = Clock::new(START.into());
    let now = clock.clone();
    let jobs = JobQueue::with_clock(move || now.load(Ordering::SeqCst));
    let cms = Cms::new(CmsParts {
        config: cms.config.clone(),
        db: cms.db.clone(),
        email: None,
        kv: cms.kv.clone(),
        operations: Operations {
            jobs: Arc::new(jobs),
            ..cms.operations.clone()
        },
    });
    Server { cms, clock }
}

impl Server {
    fn wait(&self, milliseconds: i64) {
        self.clock.fetch_add(milliseconds, Ordering::SeqCst);
    }

    async fn queue(&self, job: QueueJob) -> Id {
        let job = self.cms.queue(job.override_access(true)).await.unwrap();
        job.id().unwrap()
    }

    async fn queue_task(&self, slug: &str, input: Document) -> Id {
        self.queue(QueueJob::new().task(slug).input(input)).await
    }

    async fn queue_workflow(&self, slug: &str) -> Id {
        self.queue(QueueJob::new().workflow(slug)).await
    }

    async fn run(&self) -> RunJobsResult {
        let run = RunJobs::new().override_access(true).silent(true);
        self.cms.run(run).await.unwrap()
    }

    async fn jobs(&self) -> Vec<Document> {
        let find = Find::new("payload-jobs").sort("id");
        let page = self.cms.db.find(&DbContext::default(), find).await;
        page.unwrap().docs
    }

    async fn job(&self) -> Document {
        self.jobs().await.remove(0)
    }

    async fn run_until_done(&self) -> usize {
        for runs in 1.. {
            let result = self.run().await;
            if result.no_jobs_remaining || result.remaining_jobs_from_queried == 0 {
                return runs;
            }
            self.wait(1);
        }
        0
    }
}

fn status(result: &RunJobsResult, id: &Id) -> Value {
    result.job_status.as_ref().unwrap()[&id.to_string()]["status"].clone()
}

type Calls = Arc<Mutex<Vec<String>>>;

fn record(calls: &Calls, call: impl Into<String>) {
    calls.lock().unwrap().push(call.into());
}

fn say(calls: &Calls) -> Task {
    let calls = calls.clone();
    Task::new("say").handler(move |args: TaskArgs| {
        let text = args.input.text("text").unwrap_or_default().to_string();
        record(&calls, &*text);
        if text.starts_with("fail") {
            return Err(Error::internal("Failed on purpose"));
        }
        Ok(document! { "said": text })
    })
}

#[test]
fn a_task_runs_once_and_is_deleted() {
    let calls = Calls::default();
    run(Jobs::new().tasks([say(&calls)]), async |server| {
        let id = server.queue_task("say", document! { "text": "hi" }).await;
        let result = server.run().await;
        assert_eq!(status(&result, &id), "success");
        assert_eq!(result.remaining_jobs_from_queried, 0);
        assert!(server.jobs().await.is_empty());
        assert!(server.run().await.no_jobs_remaining);
    });
    assert_eq!(*calls.lock().unwrap(), ["hi"]);
}

#[test]
fn a_finished_job_can_be_kept() {
    let jobs = Jobs::new()
        .tasks([say(&Calls::default())])
        .delete_job_on_complete(false);
    run(jobs, async |server| {
        server.queue_task("say", document! { "text": "hi" }).await;
        server.run().await;
        let job = server.job().await;
        assert_eq!(job["completedAt"], js_date_string(START));
        assert_eq!(job["totalTried"], 1);
        assert_eq!(job["processingUntil"], Value::Null);
        assert_eq!(job["processingToken"], Value::Null);
        let entry = &job["log"][0];
        assert_eq!(entry["input"], json!({ "text": "hi" }));
        assert_eq!(entry["output"], json!({ "said": "hi" }));
        assert_eq!(entry["state"], "succeeded");
        assert_eq!(entry["taskID"], "1");
        assert_eq!(entry["id"].as_str().unwrap().len(), 24);
    });
}

#[test]
fn a_task_is_tried_again_as_often_as_wanted() {
    for (retries, runs) in [(None, 1), (Some(0), 1), (Some(3), 4)] {
        let calls = Calls::default();
        let mut task = say(&calls);
        task.retries = retries.map(Retries::from);
        run(Jobs::new().tasks([task]), async |server| {
            let id = server.queue_task("say", document! { "text": "fail" }).await;
            assert_eq!(server.run_until_done().await, runs);
            let job = server.job().await;
            assert_eq!(job["hasError"], true);
            assert_eq!(job["error"]["message"], "Failed on purpose");
            assert_eq!(job["error"]["cancelled"], false);
            assert_eq!(job["totalTried"], runs);
            assert_eq!(job["log"].as_array().unwrap().len(), runs);
            assert_eq!(job["log"][0]["state"], "failed");
            assert_eq!(job["id"], Value::from(id));
        });
        assert_eq!(calls.lock().unwrap().len(), runs);
    }
}

fn two_tasks(calls: &Calls, retries: Option<i64>, should_restore: Option<ShouldRestore>) -> Jobs {
    let mut workflow = Workflow::new("two").handler(async |args: WorkflowArgs| {
        let first = args.tasks.run("say", "first", document! { "text": "a" });
        let said = first.await?["said"].clone();
        let text = format!("fail after {}", said.as_str().unwrap_or("nothing"));
        let second = args.tasks.run("say", "second", document! { "text": text });
        second.await?;
        Ok::<_, Error>(())
    });
    workflow.retries = retries.map(Retries::from);
    let mut task = say(calls);
    task.retries = Some(Retries {
        attempts: Some(2),
        should_restore,
        ..Retries::default()
    });
    Jobs::new().tasks([task]).workflows([workflow])
}

#[test]
fn a_workflow_goes_on_after_the_last_finished_task() {
    let calls = Calls::default();
    run(two_tasks(&calls, None, None), async |server| {
        server.queue_workflow("two").await;
        assert_eq!(server.run_until_done().await, 3);
        assert_eq!(server.job().await["log"].as_array().unwrap().len(), 4);
    });
    let calls = calls.lock().unwrap();
    assert_eq!(
        *calls,
        ["a", "fail after a", "fail after a", "fail after a"]
    );
}

#[test]
fn a_finished_task_can_run_again() {
    for should_restore in [
        ShouldRestore::Always(false),
        ShouldRestore::Function(cargohold::Function::new(|args: TaskCallbackArgs| {
            assert!(args.task_status.is_some());
            false
        })),
    ] {
        let calls = Calls::default();
        run(
            two_tasks(&calls, None, Some(should_restore)),
            async |server| {
                server.queue_workflow("two").await;
                server.run_until_done().await;
            },
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls.iter().filter(|call| *call == "a").count(), 3);
    }
}

#[test]
fn the_retries_of_the_workflow_count_too() {
    run(
        two_tasks(&Calls::default(), Some(1), None),
        async |server| {
            let id = server.queue_workflow("two").await;
            assert_eq!(status(&server.run().await, &id), "error");
            server.wait(1);
            assert_eq!(
                status(&server.run().await, &id),
                "error-reached-max-retries"
            );
        },
    );
}

#[test]
fn an_error_outside_of_tasks_is_final_without_retries() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let failing = |slug: &str| {
        let attempts = attempts.clone();
        Workflow::new(slug).handler(move |_: WorkflowArgs| {
            attempts.fetch_add(1, Ordering::SeqCst);
            Err::<(), _>(Error::internal("Broken"))
        })
    };
    let jobs = Jobs::new().workflows([failing("once"), failing("often").retries(2)]);
    run(jobs, async |server| {
        server.queue_workflow("once").await;
        assert_eq!(server.run_until_done().await, 1);
        assert_eq!(server.job().await["error"]["message"], "Broken");
        assert_eq!(attempts.swap(0, Ordering::SeqCst), 1);
        server.queue_workflow("often").await;
        assert_eq!(server.run_until_done().await, 3);
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    });
}

#[test]
fn a_panic_does_not_stop_other_jobs() {
    let calls = Calls::default();
    let panics = Task::new("panics").handler(|args: TaskArgs| -> Result<Document> {
        panic!("{}", args.input.len());
    });
    run(Jobs::new().tasks([panics, say(&calls)]), async |server| {
        let broken = server.queue_task("panics", Document::new()).await;
        let fine = server.queue_task("say", document! { "text": "hi" }).await;
        let result = server.run().await;
        assert_eq!(status(&result, &broken), "error-reached-max-retries");
        assert_eq!(status(&result, &fine), "success");
    });
}

#[test]
fn waiting_time_grows() {
    for (kind, waits) in [
        (BackoffKind::Fixed, [500, 500, 500]),
        (BackoffKind::Exponential, [500, 1000, 2000]),
    ] {
        let task = say(&Calls::default()).retries(Retries::new().attempts(3).backoff(Backoff {
            delay: Some(500),
            kind,
        }));
        run(Jobs::new().tasks([task]), async |server| {
            server.queue_task("say", document! { "text": "fail" }).await;
            for wait in waits {
                assert_eq!(server.run().await.remaining_jobs_from_queried, 1);
                let now = server.clock.load(Ordering::SeqCst);
                let expected = js_date_string(now + wait);
                assert_eq!(server.job().await["waitUntil"], expected);
                server.wait(wait);
                assert!(server.run().await.no_jobs_remaining);
                server.wait(1);
            }
            let result = server.run().await;
            assert_eq!(result.remaining_jobs_from_queried, 0);
            assert!(!result.no_jobs_remaining);
        });
    }
}

#[test]
fn tasks_can_run_other_tasks() {
    let calls = Calls::default();
    let parent = Task::new("parent").handler(async |args: TaskArgs| {
        let run = args.tasks.run("say", "child", document! { "text": "hi" });
        run.await?;
        let inline = args
            .tasks
            .inline("inline", document! { "n": 1 }, |args: TaskArgs| {
                document! { "n": args.input["n"].as_i64().unwrap() + 1 }
            });
        Ok::<_, Error>(document! { "n": inline.await?["n"].clone() })
    });
    let jobs = Jobs::new()
        .tasks([parent, say(&calls)])
        .delete_job_on_complete(false);
    run(jobs, async |server| {
        server.queue_task("parent", Document::new()).await;
        server.run().await;
        let job = server.job().await;
        let parent = json!({ "taskID": "1", "taskSlug": "parent" });
        assert_eq!(job["log"][0]["parent"], parent);
        assert_eq!(job["log"][1]["taskSlug"], "inline");
        assert_eq!(job["log"][2]["output"], json!({ "n": 2 }));
        assert_eq!(job["log"][2].get("parent"), None);
    });
}

#[test]
fn callbacks_run() {
    let calls = Calls::default();
    let callback = |name: &'static str| {
        let calls = calls.clone();
        move |args: TaskCallbackArgs| {
            let text = args.input.unwrap().text("text").unwrap().to_string();
            record(&calls, format!("{name} {text}"));
        }
    };
    let task = say(&Calls::default())
        .on_success(callback("success"))
        .on_fail(callback("fail"));
    run(Jobs::new().tasks([task]), async |server| {
        for text in ["hi", "fail"] {
            server.queue_task("say", document! { "text": text }).await;
            server.run().await;
        }
    });
    assert_eq!(*calls.lock().unwrap(), ["success hi", "fail fail"]);
}

#[test]
fn unknown_slugs_fail_for_good() {
    let calls_missing = Workflow::new("callsMissing").handler(async |args: WorkflowArgs| {
        args.tasks
            .run("gone", "1", Document::new())
            .await
            .map(|_| ())
    });
    run(Jobs::new().workflows([calls_missing]), async |server| {
        server.queue_task("gone", Document::new()).await;
        server.queue_workflow("alsoGone").await;
        server.queue_workflow("callsMissing").await;
        assert_eq!(server.run().await.remaining_jobs_from_queried, 0);
        let errors: Vec<_> = server
            .jobs()
            .await
            .iter()
            .map(|job| {
                assert_eq!(job["hasError"], true);
                assert_eq!(job["totalTried"], 1);
                job["error"]["message"].as_str().unwrap().to_string()
            })
            .collect();
        assert_eq!(
            errors,
            [
                "Task 'gone' is not registered in payload.config.jobs.",
                "Workflow 'alsoGone' is not registered in payload.config.jobs.",
                "Task gone not found in workflow callsMissing",
            ]
        );
        assert!(server.run().await.no_jobs_remaining);
    });
}

#[test]
fn queues_limits_and_order_are_respected() {
    let calls = Calls::default();
    let workflow = Workflow::new("other")
        .queue("slow")
        .handler(|_: WorkflowArgs| ());
    let jobs = Jobs::new().tasks([say(&calls)]).workflows([workflow]);
    run(jobs, async |server| {
        for text in ["1", "2", "3"] {
            server.queue_task("say", document! { "text": text }).await;
            server.wait(1);
        }
        server.queue_workflow("other").await;
        let run = |run: RunJobs| server.cms.run(run.override_access(true).sequential(true));
        run(RunJobs::new().limit(1)).await.unwrap();
        run(RunJobs::new().processing_order("-id")).await.unwrap();
        assert_eq!(server.job().await["queue"], "slow");
        assert!(run(RunJobs::new()).await.unwrap().no_jobs_remaining);
        run(RunJobs::new().all_queues(true)).await.unwrap();
        assert!(server.jobs().await.is_empty());
    });
    assert_eq!(*calls.lock().unwrap(), ["1", "3", "2"]);
}

#[test]
fn a_job_waits_until_its_time() {
    run(
        Jobs::new().tasks([say(&Calls::default())]),
        async |server| {
            let job = QueueJob::new().task("say");
            server
                .queue(job.wait_until(js_date_string(START + 1000)))
                .await;
            assert!(server.run().await.no_jobs_remaining);
            server.wait(1001);
            assert!(!server.run().await.no_jobs_remaining);
        },
    );
}

fn by_user(concurrency: Concurrency) -> Jobs {
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let task = Task::new("exclusive")
        .concurrency(concurrency)
        .handler(move |_: TaskArgs| {
            let (running, most) = (running.clone(), most.clone());
            async move {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                running.fetch_sub(1, Ordering::SeqCst);
                document! { "most": most.load(Ordering::SeqCst) }
            }
        });
    Jobs::new().tasks([task]).delete_job_on_complete(false)
}

fn user_key(args: cargohold::ConcurrencyArgs) -> String {
    format!("{}:{}", args.queue, args.input["user"])
}

#[test]
fn jobs_with_the_same_key_run_one_after_the_other() {
    run(by_user(Concurrency::new(user_key)), async |server| {
        const JOBS: usize = 40;
        for _ in 0..JOBS {
            server
                .queue_task("exclusive", document! { "user": 1 })
                .await;
        }
        let mut servers = JoinSet::new();
        for _ in 0..4 {
            let server = server.clone();
            servers.spawn(async move {
                let is_open = |job: &Document| job.get("completedAt").is_none_or(Value::is_null);
                let mut runs = 0;
                while server.jobs().await.iter().any(is_open) {
                    runs += server
                        .run()
                        .await
                        .job_status
                        .map_or(0, |status| status.len());
                }
                runs
            });
        }
        assert_eq!(servers.join_all().await.iter().sum::<usize>(), JOBS);
        for job in server.jobs().await {
            assert_eq!(job["concurrencyKey"], "default:1");
            assert_eq!(job["log"][0]["output"]["most"], 1);
        }
    });
}

#[test]
fn a_new_job_can_replace_waiting_ones() {
    let concurrency = Concurrency {
        supersedes: true,
        ..Concurrency::new(user_key)
    };
    run(by_user(concurrency), async |server| {
        server
            .queue_task("exclusive", document! { "user": 2 })
            .await;
        for _ in 0..3 {
            server
                .queue_task("exclusive", document! { "user": 1 })
                .await;
        }
        assert_eq!(server.jobs().await.len(), 2);
    });
}

#[test]
fn several_servers_never_run_a_job_twice() {
    let calls = Calls::default();
    run(Jobs::new().tasks([say(&calls)]), async |server| {
        let texts: Vec<_> = (0..200).map(|number| number.to_string()).collect();
        for text in &texts {
            server
                .queue_task("say", document! { "text": text.clone() })
                .await;
        }
        let mut servers = JoinSet::new();
        for _ in 0..8 {
            let server = server.clone();
            servers.spawn(async move { while !server.run().await.no_jobs_remaining {} });
        }
        servers.join_all().await;
        let mut said = calls.lock().unwrap().clone();
        said.sort_by_key(|text| text.parse::<i64>().unwrap());
        assert_eq!(said, texts);
    });
}

fn held_job(entered: &Arc<tokio::sync::Notify>, leave: &Arc<tokio::sync::Notify>) -> Jobs {
    let (entered, leave) = (entered.clone(), leave.clone());
    let task = Task::new("held").handler(move |_: TaskArgs| {
        let (entered, leave) = (entered.clone(), leave.clone());
        async move {
            let mut left = pin!(leave.notified());
            left.as_mut().enable();
            entered.notify_one();
            left.await;
        }
    });
    Jobs::new().tasks([task]).delete_job_on_complete(false)
}

#[test]
fn a_running_job_can_be_cancelled() {
    let (entered, leave) = Default::default();
    run(held_job(&entered, &leave), async |server| {
        let id = server.queue_task("held", Document::new()).await;
        let other = server.clone();
        let running = tokio::spawn(async move { other.run().await });
        entered.notified().await;
        let cancel = CancelJobs::new().override_access(true);
        server.cms.cancel(cancel.id(id)).await.unwrap();
        leave.notify_one();
        assert!(running.await.unwrap().job_status.unwrap().is_empty());
        let job = server.job().await;
        assert_eq!(job["error"], json!({ "cancelled": true }));
        assert_eq!(job["hasError"], true);
        assert_eq!(job["completedAt"], Value::Null);
        assert_eq!(job.get("log"), None);
        assert!(server.run().await.no_jobs_remaining);
    });
}

#[test]
fn a_handler_can_cancel_its_job() {
    let calls = Calls::default();
    let cancels = Task::new("cancels")
        .retries(5)
        .handler(|_: TaskArgs| Err::<Document, _>(Error::job_cancelled("No longer needed")));
    run(Jobs::new().tasks([cancels, say(&calls)]), async |server| {
        let id = server.queue_task("cancels", Document::new()).await;
        let result = server.run().await;
        assert_eq!(status(&result, &id), "error-reached-max-retries");
        let job = server.job().await;
        assert_eq!(
            job["error"],
            json!({ "cancelled": true, "message": "No longer needed" })
        );
        assert!(server.run().await.no_jobs_remaining);
    });
}

#[test]
fn a_lost_lease_ends_the_run() {
    let (entered, leave) = Default::default();
    run(held_job(&entered, &leave), async |server| {
        server.queue_task("held", Document::new()).await;
        let other = server.clone();
        let first = tokio::spawn(async move { other.run().await });
        entered.notified().await;
        assert!(server.run().await.no_jobs_remaining);

        server.wait(20 * 60 * 1000);
        let other = server.clone();
        let second = tokio::spawn(async move { other.run().await });
        entered.notified().await;
        leave.notify_waiters();
        assert!(first.await.unwrap().job_status.unwrap().is_empty());
        assert_eq!(second.await.unwrap().job_status.unwrap().len(), 1);
        let job = server.job().await;
        assert_eq!(job["totalTried"], 1);
        assert_eq!(job["log"].as_array().unwrap().len(), 1);
    });
}

#[test]
fn a_long_job_keeps_its_lease() {
    let (entered, leave) = Default::default();
    let mut jobs = held_job(&entered, &leave);
    jobs.processing_lease.duration = 30;
    jobs.processing_lease.safety_buffer = 5;
    run(jobs, async |server| {
        server.queue_task("held", Document::new()).await;
        let other = server.clone();
        let running = tokio::spawn(async move { other.run().await });
        entered.notified().await;
        for _ in 0..10 {
            server.wait(20);
            let expected = js_date_string(server.clock.load(Ordering::SeqCst) + 30);
            while server.job().await["processingUntil"] != expected {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
            assert!(server.run().await.no_jobs_remaining);
        }
        leave.notify_one();
        assert_eq!(running.await.unwrap().job_status.unwrap().len(), 1);
    });
}

#[test]
fn steps_run_when_their_condition_holds() {
    let calls = Calls::default();
    let done = |slug: &'static str, id: &'static str| {
        move |job: Arc<Document>| {
            let path = format!("taskStatus.{slug}.{id}.complete");
            job.at(&path) == Some(&true.into())
        }
    };
    let last = calls.clone();
    let workflow = Workflow::new("steps").handler(steps([
        Step::inline("last", move |_: TaskArgs| record(&last, "last"))
            .condition(done("say", "second"))
            .completes_job(true),
        Step::task("say", "second")
            .condition(done("say", "first"))
            .input(|job| {
                job["taskStatus"]["say"]["first"]["output"]
                    .as_object()
                    .unwrap()
                    .clone()
            })
            .retries(0),
        Step::task("say", "first").input(|job| job["input"].as_object().unwrap().clone()),
    ]));
    let stuck = Workflow::new("stuck").handler(steps([Step::task("say", "never")
        .condition(|_| false)
        .completes_job(true)]));
    let fails = Workflow::new("fails").handler(steps([Step::task("say", "1")
        .input(|_| document! { "text": "fail" })
        .completes_job(true)]));
    let jobs = Jobs::new()
        .tasks([say(&calls)])
        .workflows([workflow, stuck, fails]);
    run(jobs, async |server| {
        let job = QueueJob::new().workflow("steps");
        let id = server.queue(job.input(document! { "text": "hi" })).await;
        assert_eq!(status(&server.run().await, &id), "success");
        assert_eq!(*calls.lock().unwrap(), ["hi", "", "last"]);

        for (slug, message) in [
            (
                "stuck",
                "No step of the workflow can run, and no finished step completes the job",
            ),
            ("fails", "Failed on purpose"),
        ] {
            let id = server.queue_workflow(slug).await;
            assert_eq!(
                status(&server.run().await, &id),
                "error-reached-max-retries"
            );
            let jobs = server.jobs().await;
            assert_eq!(jobs.last().unwrap()["error"]["message"], message);
        }
    });
}

#[test]
fn only_users_may_touch_jobs() {
    run(
        Jobs::new().tasks([say(&Calls::default())]),
        async |server| {
            let cms = &server.cms;
            let job = QueueJob::new().task("say");
            assert!(cms.queue(job.clone()).await.unwrap_err().is("Forbidden"));
            assert!(cms.run(RunJobs::new()).await.unwrap_err().is("Forbidden"));
            let cancel = cms.cancel(CancelJobs::new()).await;
            assert!(cancel.unwrap_err().is("Forbidden"));
            let user = cargohold::User::new("users", document! { "id": 1 });
            let mut request = cms.request(RequestOptions::default());
            request = request.with(|parts| parts.user = Some(user));
            cms.operations.jobs.queue(request, job).await.unwrap();
        },
    );
}

fn scheduled(schedule: Schedule) -> Jobs {
    let task = say(&Calls::default()).schedule([schedule]);
    let workflow = Workflow::new("nightly")
        .handler(|_: WorkflowArgs| ())
        .schedule([Schedule::new("0 0 * * *", "night")]);
    Jobs::new().tasks([task]).workflows([workflow])
}

#[test]
fn schedules_queue_a_job_for_the_next_time() {
    run(
        scheduled(Schedule::new("* * * * * *", "second")),
        async |server| {
            let handle = |queue: &str| {
                let args = HandleSchedules::new().queue(queue);
                server.cms.handle_schedules(args)
            };
            assert_eq!(handle("default").await.unwrap(), Default::default());
            let handled = handle("second").await.unwrap();
            assert_eq!(handled.queued.len(), 1);
            assert_eq!(handled.queued[0]["taskConfig"]["slug"], "say");
            assert_eq!(handled.queued[0]["waitUntil"], js_date_string(START + 1000));
            assert_eq!(handle("second").await.unwrap().skipped.len(), 1);
            let job = server.job().await;
            assert_eq!(job["meta"], json!({ "scheduled": true }));
            assert_eq!(job["waitUntil"], js_date_string(START + 1000));

            server.wait(1001);
            let run = RunJobs::new().queue("second").override_access(true);
            server.cms.run(run).await.unwrap();
            assert!(server.jobs().await.is_empty());
            let all = HandleSchedules::new().all_queues(true);
            assert_eq!(
                server.cms.handle_schedules(all).await.unwrap().queued.len(),
                2
            );

            let find = cargohold::db::FindGlobal::new("payload-jobs-stats");
            let stats = server.cms.db.find_global(&DbContext::default(), find).await;
            let run = json!({ "lastScheduledRun": js_date_string(START + 1001) });
            assert_eq!(
                stats.unwrap().unwrap()["stats"]["scheduledRuns"]["queues"],
                json!({
                    "second": { "tasks": { "say": run } },
                    "night": { "workflows": { "nightly": run } },
                })
            );
        },
    );
}

#[test]
fn several_servers_schedule_a_job_once() {
    let schedule = || Schedule::new("* * * * * *", "second");
    let with_hook = schedule().before_schedule(async |args: BeforeScheduleArgs| {
        args.default_before_schedule.clone().call(args).await
    });
    for schedule in [schedule(), with_hook] {
        run(scheduled(schedule), async |server| {
            for _ in 0..20 {
                let mut servers = JoinSet::new();
                for _ in 0..6 {
                    let server = server.clone();
                    let args = HandleSchedules::new().queue("second");
                    servers.spawn(async move { server.cms.handle_schedules(args).await });
                }
                servers.join_all().await.into_iter().for_each(|handled| {
                    assert!(handled.unwrap().errored.is_empty());
                });
                assert_eq!(server.jobs().await.len(), 1);
                server.wait(1001);
                let run = RunJobs::new().queue("second").override_access(true);
                server.cms.run(run).await.unwrap();
                assert!(server.jobs().await.is_empty());
            }
        });
    }
}

#[test]
fn schedules_can_be_changed_by_hooks() {
    let calls = Calls::default();
    let (before, after) = (calls.clone(), calls.clone());
    let schedule = Schedule::new("* * * * * *", "second")
        .before_schedule(move |args: BeforeScheduleArgs| {
            let before = before.clone();
            async move {
                let default = args.default_before_schedule.clone();
                let mut decision = default.call(args.clone()).await?;
                record(&before, decision.should_schedule.to_string());
                decision.input = Some(document! { "text": "scheduled" });
                decision.should_schedule = args.queueable.task_config.is_some();
                Ok::<_, Error>(decision)
            }
        })
        .after_schedule(move |args: AfterScheduleArgs| {
            let after = after.clone();
            async move {
                record(
                    &after,
                    format!("{:?}", args.outcome).split('(').next().unwrap(),
                );
                args.default_after_schedule.clone().call(args).await
            }
        });
    run(scheduled(schedule), async |server| {
        for _ in 0..2 {
            let args = HandleSchedules::new().queue("second");
            server.cms.handle_schedules(args).await.unwrap();
        }
        let count = Count::new("payload-jobs").filter(field("input.text").equals("scheduled"));
        let count = server.cms.db.count(&DbContext::default(), count).await;
        assert_eq!(count.unwrap().total_docs, 2);
    });
    assert_eq!(
        *calls.lock().unwrap(),
        ["true", "Success", "false", "Success"]
    );
}

struct Watched {
    inner: Arc<dyn Database>,
    calls: Arc<AtomicUsize>,
    fails: Arc<AtomicUsize>,
}

macro_rules! forward {
    ($($method:ident($args:ty) -> $output:ty;)+) => {
        #[async_trait]
        impl Database for Watched {
            fn name(&self) -> &str {
                self.inner.name()
            }

            fn default_id_type(&self) -> IdType {
                self.inner.default_id_type()
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.inner.begin_transaction().await
            }

            $(async fn $method(&self, ctx: &DbContext, args: $args) -> Result<$output> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let fail = |fails: usize| fails.checked_sub(1);
                if self.fails.try_update(Ordering::SeqCst, Ordering::SeqCst, fail).is_ok() {
                    return Err(Error::internal("The connection was lost"));
                }
                self.inner.$method(ctx, args).await
            })+
        }
    };
}

forward! {
    count(Count) -> TotalDocs;
    create(db::Create) -> Document;
    create_global(db::CreateGlobal) -> Document;
    delete_many(DeleteMany) -> ();
    find(Find) -> Page;
    find_global(db::FindGlobal) -> Option<Document>;
    update_global(db::UpdateGlobal) -> Document;
    update_jobs(UpdateJobs) -> Option<Vec<Document>>;
}

fn watched(server: &Server, jobs: JobQueue) -> (Cms, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let (calls, fails) = <(Arc<AtomicUsize>, Arc<AtomicUsize>)>::default();
    let cms = Cms::new(CmsParts {
        config: server.cms.config.clone(),
        db: Arc::new(Watched {
            inner: server.cms.db.clone(),
            calls: calls.clone(),
            fails: fails.clone(),
        }),
        email: None,
        kv: server.cms.kv.clone(),
        operations: Operations {
            jobs: Arc::new(jobs),
            ..server.cms.operations.clone()
        },
    });
    (cms, calls, fails)
}

#[test]
fn a_run_needs_few_database_calls() {
    run(
        Jobs::new().tasks([say(&Calls::default())]),
        async |server| {
            server.queue_task("say", Document::new()).await;
            let (cms, calls, _) = watched(&server, JobQueue::default());
            let run = RunJobs::new().override_access(true);
            cms.run(run).await.unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 7);
        },
    );
}

#[test]
fn crons_go_on_after_an_error() {
    let calls = Calls::default();
    let cron = AutoRunCron::new().cron("* * * * * *");
    run(Jobs::new().tasks([say(&calls)]), async |server| {
        server.queue_task("say", document! { "text": "hi" }).await;
        let (cms, _, fails) = watched(&server, JobQueue::default());
        fails.store(1, Ordering::SeqCst);
        let tick = Tick::new(cms.clone());
        auto_run(&cms, &AutoRun::Crons(vec![cron]), move || tick.clone())
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
        assert_eq!(fails.load(Ordering::SeqCst), 0);
        assert_eq!(*calls.lock().unwrap(), ["hi"]);
    });
}

#[test]
fn crons_schedule_and_run_jobs() {
    let calls = Calls::default();
    let task = say(&calls).schedule([Schedule::new("* * * * * *", "second")]);
    let cron = AutoRunCron::new().cron("* * * * * *").queue("second");
    run(Jobs::new().tasks([task]), async |server| {
        let (cms, ..) = watched(&server, JobQueue::default());
        let tick = Tick::new(cms.clone());
        auto_run(&cms, &AutoRun::Crons(vec![cron]), move || tick.clone())
            .await
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(3200)).await;
        let runs = calls.lock().unwrap().len();
        assert!((1..=3).contains(&runs), "{runs}");
    });
}

#[test]
fn anything_can_run_on_a_schedule() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        assert!(on_schedule("every day", || async {}).await.is_err());
        let runs = AtomicUsize::new(0);
        let slow_run = || async {
            runs.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        };
        let time = std::time::Duration::from_millis(3500);
        let stopped = tokio::time::timeout(time, on_schedule("* * * * * *", slow_run)).await;
        assert!(stopped.is_err());
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    });
}

async fn get(server: &Server, path: &str, user: bool) -> (u16, Value) {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let query: Document = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (name.into(), value.into()))
        .collect();
    let req = server.cms.request(RequestOptions::default()).with(|parts| {
        parts.query = Arc::new(query);
        parts.user = user.then(|| cargohold::User::new("users", document! { "id": 1 }));
    });
    let endpoints = job_endpoints();
    let endpoint = endpoints.iter().find(|endpoint| endpoint.path == path);
    let response = endpoint.unwrap().handler.call(req).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect(usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[test]
fn endpoints_schedule_and_run_jobs() {
    run(
        scheduled(Schedule::new("* * * * * *", "second")),
        async |server| {
            assert_eq!(get(&server, "/run", false).await.0, 401);
            assert_eq!(get(&server, "/handle-schedules", false).await.0, 401);
            let (status, body) = get(&server, "/handle-schedules?queue=second", true).await;
            assert_eq!((status, &body["message"]), (200, &json!("Success")));
            assert_eq!(
                body["queued"][0]["scheduleConfig"],
                json!({ "cron": "* * * * * *", "queue": "second", "hooks": {} })
            );
            assert_eq!(body["queued"][0]["taskConfig"].get("handler"), None);
            server.wait(1001);
            let (status, body) = get(&server, "/run?allQueues=true&limit=1", true).await;
            assert_eq!(status, 200);
            assert_eq!(
                body,
                json!({ "message": "Success", "noJobsRemaining": false, "remainingJobsFromQueried": 0 })
            );
            let left: Vec<_> = server.jobs().await;
            assert_eq!(left.len(), 1);
            assert_eq!(left[0]["workflowSlug"], "nightly");
        },
    );
    run(Jobs::new(), async |server| {
        let answer = (200, json!({ "message": "No jobs to run." }));
        assert_eq!(get(&server, "/run", false).await, answer);
    });
}

#[test]
fn updates_need_a_lease() {
    run(
        Jobs::new().tasks([say(&Calls::default())]),
        async |server| {
            server.queue_task("say", Document::new()).await;
            let claim = document! { "processingToken": "other", "processingUntil": js_date_string(START + 1) };
            let ctx = DbContext::default();
            server
                .cms
                .db
                .update_jobs(&ctx, UpdateJobs::new(claim))
                .await
                .unwrap();
            assert!(server.run().await.no_jobs_remaining);
            server.wait(1);
            assert!(!server.run().await.no_jobs_remaining);
        },
    );
}
