use cargohold::{Result, WorkflowArgs};

use crate::jobs;

pub async fn retries_test_handler(args: WorkflowArgs) -> Result<()> {
    jobs::create_twice(args, "CreateSimple").await
}
