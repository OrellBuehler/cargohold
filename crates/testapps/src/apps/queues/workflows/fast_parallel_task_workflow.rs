use cargohold::{Result, TaskArgs, WorkflowArgs, document};
use tokio::task::JoinSet;

pub async fn fast_parallel_task_handler(args: WorkflowArgs) -> Result<()> {
    let amount = args.job["input"]["amount"].as_u64().unwrap_or(0);
    let mut running = JoinSet::new();
    for number in 1..=amount {
        let id = format!("fast parallel task {number}");
        let task = move |_: TaskArgs| document! { "taskID": number.to_string() };
        running.spawn(args.tasks.inline(id, document! { "test": number }, task));
    }
    running
        .join_all()
        .await
        .into_iter()
        .try_for_each(|result| result.map(|_| ()))
}
