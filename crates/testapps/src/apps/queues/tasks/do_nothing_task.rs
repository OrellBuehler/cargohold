use cargohold::{TaskArgs, TaskOutput, document};

pub fn do_nothing_task_handler(args: TaskArgs) -> TaskOutput {
    document! { "message": args.input["message"].clone() }
}
