use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/throwsInHandlerNoRetries.ts:7
//
// () => {
//   throw new Error('This workflow throws in its handler')
// }
pub fn throws_in_handler_no_retries_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/throwsInHandlerNoRetries.ts:7",
    ))
}
