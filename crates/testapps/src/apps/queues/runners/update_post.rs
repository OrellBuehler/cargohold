use cargohold::{
    Error, Id, LocalApi, Result, TaskArgs, TaskOutput, UpdateById, document,
    js::{Js, Prop},
};

pub async fn update_post_step1(args: TaskArgs) -> Result<TaskOutput> {
    let post = args.input.prop("post");
    let id = post.and_then(|post| Id::from_value(post.prop("id").unwrap_or(post)));
    let id = id.ok_or_else(|| Error::internal("No post ID provided"))?;
    let message = args.input.prop("message").to_text();
    let data = document! { "jobStep1Ran": message.clone() };
    let update = UpdateById::new("posts", id, data).override_access(true);
    args.req.cms.update_by_id(update.req(&args.req)).await?;
    Ok(document! { "messageTwice": message.repeat(2) })
}

pub async fn update_post_step2(args: TaskArgs) -> Result<()> {
    let post = args.input.prop("post");
    let id = post.and_then(|post| Id::from_value(post.prop("id").unwrap_or(post)));
    let id = id.ok_or_else(|| Error::internal("No post ID provided"))?;
    let statuses = args.job.prop("taskStatus").prop("UpdatePost");
    let output = statuses.prop("1").prop("output").prop("messageTwice");
    let message = args.input.prop("messageTwice").to_text() + &output.to_text();
    let data = document! { "jobStep2Ran": message };
    let update = UpdateById::new("posts", id, data).override_access(true);
    args.req.cms.update_by_id(update.req(&args.req)).await?;
    Ok(())
}
