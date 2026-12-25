use cargohold::{Error, Result, TaskArgs, TaskOutput};

// Not ported yet: queues/tasks/DoNothingTask.ts:15
//
// async ({ input }) => {
//   return {
//     output: {
//       message: input.message,
//     },
//   }
// }
pub fn do_nothing_task_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("queues/tasks/DoNothingTask.ts:15"))
}
