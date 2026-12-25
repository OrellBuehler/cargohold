use cargohold::{
    Document, Result, WorkflowArgs,
    js::{Assign, Prop},
};

pub async fn update_post_handler(args: WorkflowArgs) -> Result<()> {
    args.tasks
        .run(
            "UpdatePost",
            "1",
            Document::new()
                .with("post", args.job.prop("input").prop("post"))
                .with("message", args.job.prop("input").prop("message")),
        )
        .await?;
    args.tasks
        .run(
            "UpdatePostStep2",
            "2",
            Document::new()
                .with(
                    "post",
                    args.tasks
                        .job()
                        .prop("taskStatus")
                        .prop("UpdatePost")
                        .prop("1")
                        .prop("input")
                        .prop("post"),
                )
                .with(
                    "messageTwice",
                    args.tasks
                        .job()
                        .prop("taskStatus")
                        .prop("UpdatePost")
                        .prop("1")
                        .prop("output")
                        .prop("messageTwice"),
                ),
        )
        .await?;
    Ok(())
}
