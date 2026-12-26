use cargohold::{
    Document, Error, Result, TaskArgs, WorkflowArgs,
    db::{self, DbContext},
    document,
};
use tokio::task::JoinSet;

pub async fn parallel_task_handler(args: WorkflowArgs) -> Result<()> {
    let amount = args.job["input"]["amount"].as_u64().unwrap_or(0);
    let mut running = JoinSet::new();
    for number in 1..=amount {
        let title = format!("parallel task {number}");
        let id = title.clone();
        let task = move |args: TaskArgs| {
            let create = db::Create::new("simple", document! { "title": title.clone() });
            async move {
                let simple = args
                    .req
                    .cms
                    .db
                    .create(&DbContext::default(), create)
                    .await?;
                Ok::<_, Error>(document! { "simpleID": simple["id"].clone() })
            }
        };
        running.spawn(args.tasks.inline(id, Document::new(), task));
    }
    running
        .join_all()
        .await
        .into_iter()
        .try_for_each(|result| result.map(|_| ()))
}
