use cargohold::{Result, WorkflowArgs};

use crate::jobs;

pub async fn workflow_no_retries_set_handler(args: WorkflowArgs) -> Result<()> {
    jobs::create_twice(args, "CreateSimple").await
}
