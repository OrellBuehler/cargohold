use cargohold::{
    AfterScheduleArgs, BeforeScheduleArgs, Create, Document, LocalApi, Result, ScheduleDecision,
    TaskArgs, TaskOutput, document,
    js::{Assign, Prop, log},
};

pub async fn every_second_before_schedule(args: BeforeScheduleArgs) -> Result<ScheduleDecision> {
    let decision = args.default_before_schedule.clone().call(args).await?;
    Ok(ScheduleDecision {
        input: Some(document! { "message": "This task runs every second" }),
        ..decision
    })
}

pub async fn every_second_after_schedule(args: AfterScheduleArgs) -> Result<()> {
    args.default_after_schedule.clone().call(args).await
}

pub async fn every_second_handler(args: TaskArgs) -> Result<TaskOutput> {
    log::info(args.input.prop("message"));
    args.req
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
    Ok(Document::new())
}
