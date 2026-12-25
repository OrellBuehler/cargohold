use cargohold::{
    Create, Document, Error, LocalApi, Result, TaskArgs, TaskOutput,
    js::{Assign, Js, Prop},
};

pub async fn create_simple_retries_undefined_handler(args: TaskArgs) -> Result<TaskOutput> {
    if args.input.prop("shouldFail").is_truthy() {
        return Err(Error::internal("Failed on purpose").with_name("Error"));
    }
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
