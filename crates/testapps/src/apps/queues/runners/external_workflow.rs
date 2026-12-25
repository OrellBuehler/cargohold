use cargohold::{
    Document, Result, WorkflowArgs,
    js::{Assign, Prop},
};

pub async fn external_workflow_handler(args: WorkflowArgs) -> Result<()> {
    args.tasks
        .run(
            "ExternalTask",
            "1",
            Document::new().with("message", args.job.prop("input").prop("message")),
        )
        .await?;
    Ok(())
}
