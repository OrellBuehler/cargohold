use cargohold::{
    AfterScheduleArgs, BeforeScheduleArgs, Result, RunnableJobs, ScheduleDecision, TaskArgs,
    count_runnable_or_active_jobs, document,
};

use crate::jobs;

pub async fn every_second_max2_before_schedule(
    args: BeforeScheduleArgs,
) -> Result<ScheduleDecision> {
    let queueable = &args.queueable;
    let jobs = RunnableJobs {
        only_scheduled: false,
        queue: queueable.schedule_config.queue.clone(),
        task_slug: queueable.task_config.as_ref().map(|task| task.slug.clone()),
        workflow_slug: None,
    };
    Ok(ScheduleDecision {
        input: Some(document! { "message": "This task runs every second - max 2 per second" }),
        should_schedule: count_runnable_or_active_jobs(&args.req, jobs).await? <= 1,
        wait_until: queueable.wait_until.clone(),
    })
}

pub async fn every_second_max2_after_schedule(args: AfterScheduleArgs) -> Result<()> {
    args.default_after_schedule.clone().call(args).await
}

pub async fn every_second_max2_handler(args: TaskArgs) -> Result<()> {
    jobs::create_simple(&args.req, args.input["message"].clone()).await?;
    Ok(())
}
