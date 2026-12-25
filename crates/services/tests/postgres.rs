use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use cargohold::{
    Cms, Concurrency, ConcurrencyArgs, Config, DocumentExt, HandleSchedules, Jobs, LocalApi,
    Postgres, QueueJob, RunJobs, Schedule, Start, Task, TaskArgs, db::PushSchema, document,
    postgres, start_with,
};
use tokio::task::JoinSet;
use tokio_postgres::NoTls;

const SERVERS: usize = 4;

fn with_servers<F: Future<Output = ()>>(
    name: &str,
    jobs: impl Fn() -> Jobs,
    test: impl FnOnce(Vec<Cms>) -> F,
) {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (client, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
        tokio::spawn(connection);
        let database = format!("cargohold_services_{name}");
        for statement in ["drop database if exists", "create database"] {
            let statement = format!("{statement} {database}");
            client.batch_execute(&statement).await.unwrap();
        }
        let (server, _) = url.rsplit_once('/').unwrap();
        let mut servers = Vec::new();
        for number in 0..SERVERS {
            let db: Postgres = postgres(format!("{server}/{database}"));
            let mode = match number {
                0 => Start::Development(PushSchema::default()),
                _ => Start::Production,
            };
            let config = Config::new("secret", db).jobs(jobs());
            servers.push(start_with(config, mode).await.unwrap());
        }
        test(servers).await;
        let statement = format!("drop database {database} with (force)");
        client.batch_execute(&statement).await.unwrap();
    });
}

async fn on_all<F>(servers: &[Cms], work: impl Fn(Cms) -> F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let mut running = JoinSet::new();
    for server in servers {
        running.spawn(work(server.clone()));
    }
    running.join_all().await;
}

async fn run_all(cms: Cms) {
    let run = || RunJobs::new().override_access(true);
    while !cms.run(run()).await.unwrap().no_jobs_remaining {}
}

#[test]
fn several_servers_never_run_a_job_twice() {
    const JOBS: i64 = 200;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let jobs = || {
        let seen = seen.clone();
        let task = Task::new("number").handler(move |args: TaskArgs| {
            let number = args.input["number"].as_i64().unwrap();
            seen.lock().unwrap().push(number);
        });
        Jobs::new().tasks([task])
    };
    with_servers("once", jobs, async |servers| {
        for number in 0..JOBS {
            let job = QueueJob::new().task("number");
            let job = job.input(document! { "number": number });
            servers[0].queue(job.override_access(true)).await.unwrap();
        }
        on_all(&servers, run_all).await;
        let mut seen = seen.lock().unwrap().clone();
        seen.sort_unstable();
        assert!(seen.into_iter().eq(0..JOBS));
    });
}

#[test]
fn a_finished_job_is_not_run_again() {
    const JOBS: usize = 150;
    let runs = Arc::new(AtomicUsize::new(0));
    let jobs = || {
        let runs = runs.clone();
        let task = Task::new("count").handler(move |_: TaskArgs| {
            runs.fetch_add(1, Ordering::SeqCst);
        });
        Jobs::new().delete_job_on_complete(false).tasks([task])
    };
    with_servers("finished", jobs, async |servers| {
        for _ in 0..JOBS {
            let job = QueueJob::new().task("count").override_access(true);
            let id = servers[0].queue(job).await.unwrap().id().unwrap();
            let workers: Vec<_> = servers.iter().cycle().take(12).cloned().collect();
            on_all(&workers, move |cms: Cms| {
                let mut run = RunJobs::new().override_access(true);
                run.id = Some(id.clone());
                async move {
                    cms.run(run).await.unwrap();
                }
            })
            .await;
        }
        assert_eq!(runs.load(Ordering::SeqCst), JOBS);
    });
}

#[test]
fn several_servers_run_jobs_with_the_same_key_one_after_the_other() {
    const JOBS: usize = 30;
    let counts = Arc::new([const { AtomicUsize::new(0) }; 3]);
    let jobs = || {
        let counts = counts.clone();
        let task = Task::new("exclusive")
            .concurrency(Concurrency::new(|_: ConcurrencyArgs| "key".into()))
            .handler(move |_: TaskArgs| {
                let counts = counts.clone();
                async move {
                    let [running, most, total] = &*counts;
                    most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(2)).await;
                    running.fetch_sub(1, Ordering::SeqCst);
                    total.fetch_add(1, Ordering::SeqCst);
                }
            });
        Jobs::new().tasks([task])
    };
    with_servers("exclusive", jobs, async |servers| {
        for _ in 0..JOBS {
            let job = QueueJob::new().task("exclusive").override_access(true);
            servers[0].queue(job).await.unwrap();
        }
        while counts[2].load(Ordering::SeqCst) < JOBS {
            on_all(&servers, run_all).await;
        }
        assert_eq!(counts[1].load(Ordering::SeqCst), 1);
        assert_eq!(counts[2].load(Ordering::SeqCst), JOBS);
    });
}

#[test]
fn several_servers_schedule_a_job_once() {
    let jobs = || {
        let task = Task::new("hourly").handler(|_: TaskArgs| ());
        Jobs::new().tasks([task.schedule([Schedule::new("0 * * * *", "default")])])
    };
    with_servers("schedules", jobs, async |servers| {
        for _ in 0..10 {
            on_all(&servers, async |cms: Cms| {
                let handled = cms.handle_schedules(HandleSchedules::new()).await;
                assert!(handled.unwrap().errored.is_empty());
            })
            .await;
            let find = || cargohold::Find::new("payload-jobs").override_access(true);
            let found = servers[0].find(find()).await.unwrap();
            assert_eq!(found.docs.len(), 1);
            let id = found.docs[0].id().unwrap();
            let delete = cargohold::DeleteById::new("payload-jobs", id).override_access(true);
            servers[0].delete_by_id(delete).await.unwrap();
        }
    });
}
