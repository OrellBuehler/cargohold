use cargohold::{Result, WorkflowArgs};

use crate::jobs;

pub async fn exclusive_concurrency_handler(args: WorkflowArgs) -> Result<()> {
    jobs::start_and_complete(args, "").await
}
