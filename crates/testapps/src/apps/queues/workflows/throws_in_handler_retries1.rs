use cargohold::{Error, Result, WorkflowArgs};

pub fn throws_in_handler_retries1_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::internal("This workflow throws in its handler").with_name("Error"))
}
