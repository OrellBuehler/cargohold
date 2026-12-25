use cargohold::{Error, Result, TaskArgs, TaskOutput};

pub fn throw_error_handler(_: TaskArgs) -> Result<TaskOutput> {
    Err(Error::internal("failed").with_name("Error"))
}
