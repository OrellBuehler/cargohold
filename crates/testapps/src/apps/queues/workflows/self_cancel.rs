use cargohold::{
    Error, Result, WorkflowArgs,
    js::{Js, Prop},
};

pub fn self_cancel_handler(args: WorkflowArgs) -> Result<()> {
    if args.job.prop("input").prop("shouldCancel").is_truthy() {
        return Err(Error::job_cancelled("Job was cancelled"));
    }
    Err(Error::internal("Failed, not cancelled").with_name("Error"))
}
