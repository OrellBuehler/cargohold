use cargohold::{
    Document, Error, Function, Result, RunTask, TaskArgs, TaskOutput, TaskReference, WorkflowArgs,
};

use crate::jobs;

pub async fn retries_rollback_test_handler(args: WorkflowArgs) -> Result<()> {
    jobs::count(&args.req, &args.job, "amountRetried").await?;
    let message = jobs::job_message(&args);
    let task = move |args: TaskArgs| {
        let message = message.clone();
        async move { jobs::create_simple(&args.req, message).await }
    };
    args.tasks.inline("1", Document::new(), task).await?;
    let task = async |args: TaskArgs| {
        jobs::create_simple(&args.req, "should not exist").await?;
        Err::<TaskOutput, _>(Error::internal("Failed on purpose"))
    };
    args.tasks
        .start(RunTask {
            id: "2".into(),
            input: Document::new(),
            retries: Some(4.into()),
            task: TaskReference::Inline(Function::new(task)),
        })
        .await?;
    Ok(())
}
