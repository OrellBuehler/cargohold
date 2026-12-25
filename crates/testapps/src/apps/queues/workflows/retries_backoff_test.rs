use cargohold::{
    Backoff, BackoffKind, DeleteById, Document, DocumentExt, Error, Function, LocalApi, Result,
    Retries, RunTask, TaskArgs, TaskReference, Value, WorkflowArgs, js::Prop, json, now_iso,
};

use crate::jobs;

pub async fn retries_backoff_test_handler(args: WorkflowArgs) -> Result<()> {
    jobs::count(&args.req, &args.job, "amountRetried").await?;
    let task = async |args: TaskArgs| {
        let status = args.job.prop("taskStatus").prop("inline").prop("1");
        let tried = status
            .prop("totalTried")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let simple = jobs::simple("should not exist").req(&args.req);
        let simple = args.req.cms.create(simple).await?;
        jobs::change_input(&args.req, &args.job, |input| {
            let times = input.entry("timeTried").or_insert_with(|| json!({}));
            times[tried.to_string()] = now_iso().into();
        })
        .await?;
        if tried < 4 {
            let delete = DeleteById::new("simple", simple.id().unwrap_or_default());
            let delete = delete.override_access(true).req(&args.req);
            args.req.cms.delete_by_id(delete).await?;
            return Err(Error::internal("Failed on purpose"));
        }
        Ok(())
    };
    let retries = Retries::new().attempts(4).backoff(Backoff {
        delay: Some(300),
        kind: BackoffKind::Exponential,
    });
    args.tasks
        .start(RunTask {
            id: "1".into(),
            input: Document::new(),
            retries: Some(retries),
            task: TaskReference::Inline(Function::new(task)),
        })
        .await?;
    Ok(())
}
