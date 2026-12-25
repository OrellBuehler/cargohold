use cargohold::{
    AfterScheduleArgs, BeforeScheduleArgs, Result, ScheduleDecision, TaskArgs, document,
};

use crate::jobs;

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

pub async fn every_second_handler(args: TaskArgs) -> Result<()> {
    jobs::create_simple(&args.req, args.input["message"].clone()).await?;
    Ok(())
}
