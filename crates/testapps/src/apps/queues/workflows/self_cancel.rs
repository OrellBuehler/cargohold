use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/selfCancel.ts:14
//
// ({ job }) => {
//   if (job.input.shouldCancel) {
//     throw new JobCancelledError('Job was cancelled')
//   }
//   throw new Error('Failed, not cancelled')
// }
pub fn self_cancel_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented("queues/workflows/selfCancel.ts:14"))
}
