use cargohold::{
    Result, TaskArgs, TaskOutput,
    js::{Js, Prop},
};

use crate::jobs;

pub async fn create_simple_retries_undefined_handler(args: TaskArgs) -> Result<TaskOutput> {
    let message = args.input.prop("message").to_text();
    jobs::create_or_fail(args, message).await
}
