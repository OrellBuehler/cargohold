use cargohold::{Error, Result, TaskArgs, WorkflowArgs, document};

use crate::jobs;

pub async fn sub_task_handler(args: WorkflowArgs) -> Result<()> {
    let input = document! { "message": jobs::job_message(&args) };
    let task = async |args: TaskArgs| {
        let mut created = Vec::new();
        for id in ["create doc 1", "create doc 2"] {
            let task = async |args: TaskArgs| {
                jobs::create_simple(&args.req, args.input["message"].clone()).await
            };
            created.push(args.tasks.inline(id, args.input.clone(), task).await?);
        }
        Ok::<_, Error>(document! {
            "simpleID1": created[0]["simpleID"].clone(),
            "simpleID2": created[1]["simpleID"].clone(),
        })
    };
    args.tasks.inline("create two docs", input, task).await?;
    Ok(())
}
