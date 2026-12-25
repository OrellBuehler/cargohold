use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/failsImmediately.ts:7
//
// () => {
//   throw new Error('This workflow fails immediately')
// }
pub fn fails_immediately_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/failsImmediately.ts:7",
    ))
}
