use cargohold::{
    Document, Error, LocalApi, Result, TaskArgs, TaskOutput, UpdateById,
    js::{Assign, Js, Prop, add},
};

pub async fn update_post_step1(args: TaskArgs) -> Result<TaskOutput> {
    let post_id = if args.input.prop("post").type_of() == "string"
        || args.input.prop("post").type_of() == "number"
    {
        args.input.prop("post").cloned()
    } else {
        args.input.prop("post").prop("id").cloned()
    };
    if !post_id.is_truthy() {
        return Err(Error::internal("No post ID provided").with_name("Error"));
    }
    args.req
        .cms
        .update_by_id(
            UpdateById::new(
                "posts",
                post_id.to_id(),
                Document::new().with("jobStep1Ran", args.input.prop("message")),
            )
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(Document::new().with(
        "messageTwice",
        add(args.input.prop("message"), args.input.prop("message")),
    ))
}

pub async fn update_post_step2(args: TaskArgs) -> Result<TaskOutput> {
    let post_id = if args.input.prop("post").type_of() == "string"
        || args.input.prop("post").type_of() == "number"
    {
        args.input.prop("post").cloned()
    } else {
        args.input.prop("post").prop("id").cloned()
    };
    if !post_id.is_truthy() {
        return Err(Error::internal("No post ID provided").with_name("Error"));
    }
    args.req
        .cms
        .update_by_id(
            UpdateById::new(
                "posts",
                post_id.to_id(),
                Document::new().with(
                    "jobStep2Ran",
                    add(
                        args.input.prop("messageTwice"),
                        args.tasks
                            .job()
                            .prop("taskStatus")
                            .prop("UpdatePost")
                            .prop("1")
                            .prop("output")
                            .prop("messageTwice"),
                    ),
                ),
            )
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(Document::new())
}
