use cargohold::{Error, Result, TaskArgs, TaskOutput, WorkflowArgs, document};

use crate::jobs;

pub async fn sub_task_fails_handler(args: WorkflowArgs) -> Result<()> {
    let input = document! { "message": jobs::job_message(&args) };
    let task = async |args: TaskArgs| {
        let first = async |args: TaskArgs| {
            let output = jobs::create_simple(&args.req, args.input["message"].clone()).await?;
            jobs::count(&args.req, &args.job, "amountTask1Retried").await?;
            Ok::<_, Error>(output)
        };
        let id = "create doc 1 - succeeds";
        let first = args.tasks.inline(id, args.input.clone(), first).await?;
        let second = async |args: TaskArgs| {
            jobs::count(&args.req, &args.job, "amountTask2Retried").await?;
            Err::<TaskOutput, _>(Error::internal("Failed on purpose"))
        };
        let id = "create doc 2 - fails";
        args.tasks.inline(id, args.input.clone(), second).await?;
        Ok::<_, Error>(document! { "simpleID1": first["simpleID"].clone() })
    };
    args.tasks.inline("create two docs", input, task).await?;
    Ok(())
}
