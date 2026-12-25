use cargohold::{
    AfterScheduleArgs, BeforeScheduleArgs, Error, Result, ScheduleDecision, TaskArgs, TaskOutput,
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

// Not ported yet: queues/tasks/EverySecondTask.ts:40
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
pub fn every_second_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("queues/tasks/EverySecondTask.ts:40"))
}
