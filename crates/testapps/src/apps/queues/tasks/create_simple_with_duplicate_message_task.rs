use cargohold::{
    Create, Document, Error, LocalApi, Result, TaskArgs, TaskOutput,
    js::{Assign, Js, Prop, add},
};

pub async fn create_simple_with_duplicate_message_handler(args: TaskArgs) -> Result<TaskOutput> {
    if args.input.prop("shouldFail").is_truthy() {
        return Err(Error::internal("Failed on purpose").with_name("Error"));
    }
    let new_simple = args
        .req
        .cms
        .create(
            Create::new(
                "simple",
                Document::new().with(
                    "title",
                    add(args.input.prop("message"), args.input.prop("message")),
                ),
            )
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(Document::new().with("simpleID", new_simple.prop("id")))
}
