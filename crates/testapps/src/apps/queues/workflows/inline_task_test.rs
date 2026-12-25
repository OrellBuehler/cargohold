use cargohold::{Result, TaskArgs, WorkflowArgs, document};

use crate::jobs;

pub async fn inline_task_test_handler(args: WorkflowArgs) -> Result<()> {
    let input = document! { "message": jobs::job_message(&args) };
    let task =
        async |args: TaskArgs| jobs::create_simple(&args.req, args.input["message"].clone()).await;
    args.tasks.inline("1", input, task).await?;
    Ok(())
}
