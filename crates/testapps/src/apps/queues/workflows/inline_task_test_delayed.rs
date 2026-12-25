use std::time::Duration;

use cargohold::{Error, Result, TaskArgs, WorkflowArgs, document};
use tokio::time::sleep;

use crate::jobs;

pub async fn inline_task_test_delayed_handler(args: WorkflowArgs) -> Result<()> {
    let input = document! { "message": jobs::job_message(&args) };
    let task = async |args: TaskArgs| {
        sleep(Duration::from_millis(100)).await;
        let output = jobs::create_simple(&args.req, args.input["message"].clone()).await?;
        sleep(Duration::from_millis(100)).await;
        Ok::<_, Error>(output)
    };
    args.tasks.inline("1", input, task).await?;
    Ok(())
}
