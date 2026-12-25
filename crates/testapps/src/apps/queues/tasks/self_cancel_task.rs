use cargohold::{Error, Result, TaskArgs, TaskOutput};

// Not ported yet: queues/tasks/SelfCancelTask.ts:15
//
// ({ input }) => {
//   if (input.shouldCancel) {
//     console.log('222throwing error')
//     throw new JobCancelledError('Task was cancelled')
//   }
//   throw new Error('Failed, not cancelled')
// }
pub fn self_cancel_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("queues/tasks/SelfCancelTask.ts:15"))
}
