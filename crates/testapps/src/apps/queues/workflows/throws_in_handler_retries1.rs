use cargohold::{Error, Result, WorkflowArgs};

// Not ported yet: queues/workflows/throwsInHandlerRetries1.ts:7
//
// () => {
//   throw new Error('This workflow throws in its handler')
// }
pub fn throws_in_handler_retries1_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::not_implemented(
        "queues/workflows/throwsInHandlerRetries1.ts:7",
    ))
}
