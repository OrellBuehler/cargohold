use cargohold::{Error, Result, WorkflowArgs};

pub fn throws_in_handler_no_retries_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::internal("This workflow throws in its handler").with_name("Error"))
}
