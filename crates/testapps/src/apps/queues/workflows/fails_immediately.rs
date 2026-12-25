use cargohold::{Error, Result, WorkflowArgs};

pub fn fails_immediately_handler(_: WorkflowArgs) -> Result<()> {
    Err(Error::internal("This workflow fails immediately").with_name("Error"))
}
