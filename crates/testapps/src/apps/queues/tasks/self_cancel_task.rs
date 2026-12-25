use cargohold::{
    Error, Result, TaskArgs, TaskOutput,
    js::{Js, Prop, log},
};

pub fn self_cancel_handler(args: TaskArgs) -> Result<TaskOutput> {
    if args.input.prop("shouldCancel").is_truthy() {
        log::info("222throwing error");
        return Err(Error::job_cancelled("Task was cancelled"));
    }
    Err(Error::internal("Failed, not cancelled").with_name("Error"))
}
