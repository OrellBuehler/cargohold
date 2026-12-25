use cargohold::{
    AfterScheduleArgs, BeforeScheduleArgs, Create, Document, Error, LocalApi, Result,
    ScheduleDecision, TaskArgs, TaskOutput,
    js::{Assign, Prop, log},
};

// Not ported yet: queues/tasks/EverySecondTask.ts:9
//
// async (args) => {
//   const result = await args.defaultBeforeSchedule(args) // Handles verifying that there are no jobs already scheduled or processing
//   return {
//     ...result,
//     input: {
//       message: 'This task runs every second',
//     },
//   }
// }
pub fn every_second_before_schedule(_: BeforeScheduleArgs) -> Result<ScheduleDecision> {
    Err(Error::not_implemented("queues/tasks/EverySecondTask.ts:9"))
}

// Not ported yet: queues/tasks/EverySecondTask.ts:18
//
// async (args) => {
//   await args.defaultAfterSchedule(args) // Handles updating the payload-jobs-stats global
//   args.req.payload.logger.info(
//     'EverySecond task scheduled: ' +
//       (args.status === 'success'
//         ? String(args.job.id)
//         : args.status === 'skipped'
//           ? 'skipped'
//           : 'error'),
//   )
// }
pub fn every_second_after_schedule(_: AfterScheduleArgs) -> Result<()> {
    Err(Error::not_implemented("queues/tasks/EverySecondTask.ts:18"))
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
