use cargohold::{Result, WorkflowArgs, document};

pub async fn update_post_handler(args: WorkflowArgs) -> Result<()> {
    let input = document! {
        "post": args.job["input"]["post"].clone(),
        "message": args.job["input"]["message"].clone(),
    };
    args.tasks.run("UpdatePost", "1", input).await?;
    let job = args.tasks.job();
    let status = &job["taskStatus"]["UpdatePost"]["1"];
    let input = document! {
        "post": status["input"]["post"].clone(),
        "messageTwice": status["output"]["messageTwice"].clone(),
    };
    args.tasks.run("UpdatePostStep2", "2", input).await?;
    Ok(())
}
