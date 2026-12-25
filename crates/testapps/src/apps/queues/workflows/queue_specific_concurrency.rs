use cargohold::{
    Result, WorkflowArgs,
    js::{Js, Prop},
};

use crate::jobs;

pub async fn queue_specific_concurrency_handler(args: WorkflowArgs) -> Result<()> {
    let queue = args.job.prop("queue").to_text();
    jobs::start_and_complete(args, &format!("{queue}:")).await
}
