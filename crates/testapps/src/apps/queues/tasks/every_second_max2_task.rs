use cargohold::{
    AfterScheduleArgs, BeforeScheduleArgs, Error, Result, ScheduleDecision, TaskArgs, TaskOutput,
};

// Not ported yet: queues/tasks/EverySecondMax2Task.ts:14
//
// async ({ queueable, req }) => {
//   const runnableOrActiveJobsForQueue = await countRunnableOrActiveJobsForQueue({
//     queue: queueable.scheduleConfig.queue,
//     req,
//     taskSlug: queueable.taskConfig?.slug,
//     workflowSlug: queueable.workflowConfig?.slug as WorkflowSlug,
//     onlyScheduled: false, // Set to false, used to test it
//   })
//
//   return {
//     input: {
//       message: 'This task runs every second - max 2 per second',
//     },
//     shouldSchedule: runnableOrActiveJobsForQueue <= 1,
//     waitUntil: queueable.waitUntil,
//   }
// }
pub fn every_second_max2_before_schedule(_: BeforeScheduleArgs) -> Result<ScheduleDecision> {
    Err(Error::not_implemented(
        "queues/tasks/EverySecondMax2Task.ts:14",
    ))
}

// Not ported yet: queues/tasks/EverySecondMax2Task.ts:31
//
// async (args) => {
//   await args.defaultAfterSchedule(args) // Handles updating the payload-jobs-stats global
//   args.req.payload.logger.info(
//     'EverySecondMax2 task scheduled: ' +
//       (args.status === 'success'
//         ? String(args.job.id)
//         : args.status === 'skipped'
//           ? 'skipped'
//           : 'error'),
//   )
// }
pub fn every_second_max2_after_schedule(_: AfterScheduleArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/tasks/EverySecondMax2Task.ts:31",
    ))
}

// Not ported yet: queues/tasks/EverySecondMax2Task.ts:53
//
// async ({ input, req }) => {
//   req.payload.logger.info(input.message)
//
//   await req.payload.create({
//     collection: 'simple',
//     data: {
//       title: input.message,
//     },
//     req,
//     overrideAccess: true,
//   })
//   return {
//     output: {},
//   }
// }
pub fn every_second_max2_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented(
        "queues/tasks/EverySecondMax2Task.ts:53",
    ))
}
