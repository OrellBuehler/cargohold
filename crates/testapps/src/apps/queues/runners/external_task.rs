use cargohold::{
    Create, Document, LocalApi, Result, TaskArgs, TaskOutput,
    js::{Assign, Prop},
};

pub async fn external_task_handler(args: TaskArgs) -> Result<TaskOutput> {
    let new_simple = args
        .req
        .cms
        .create(
            Create::new(
                "simple",
                Document::new().with("title", args.input.prop("message")),
            )
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(Document::new().with("simpleID", new_simple.prop("id")))
}
