use cargohold::{Error, Result, TaskArgs, TaskOutput};

// Not ported yet: queues/tasks/ThrowErrorTask.ts:8
//
// () => {
//   throw new Error('failed')
// }
pub fn throw_error_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::not_implemented("queues/tasks/ThrowErrorTask.ts:8"))
}
