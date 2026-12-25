use cargohold::{Result, WorkflowArgs};

use crate::jobs;

pub async fn workflow_retries2_tasks_retries_undefined_handler(args: WorkflowArgs) -> Result<()> {
    jobs::create_twice(args, "CreateSimpleRetriesUndefined").await
}
