use std::{error::Error as StdError, fmt};

use cargohold_contracts::{Document, Error, Retries, Value, json};

const ABORTED: &str = "JobRunAbortedError";
const CANCELLED: &str = "JobCancelledError";

pub(super) fn aborted(id: &str) -> Error {
    Error::internal(format!("Job {id} can no longer be updated by this runner")).with_name(ABORTED)
}

pub(super) fn is_aborted(error: &Error) -> bool {
    error.is(ABORTED)
}

pub(super) fn is_cancelled(error: &Error) -> bool {
    error.is(CANCELLED)
}

pub(super) fn ends_run(error: &Error) -> bool {
    is_aborted(error) || is_cancelled(error)
}

#[derive(Clone, Debug)]
pub(super) struct TaskFailure {
    pub message: String,
    pub executed_at: String,
    pub id: String,
    pub input: Option<Document>,
    pub parent: Option<Value>,
    pub retries: Retries,
    pub slug: String,
    pub status: Option<Document>,
}

impl fmt::Display for TaskFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl StdError for TaskFailure {}

impl TaskFailure {
    pub fn of(error: &Error) -> Option<&Self> {
        error.source.as_ref()?.downcast_ref()
    }
}

pub(super) fn error_json(message: &str) -> Value {
    json!({
        "name": "Error",
        "cancelled": false,
        "message": message,
        "stack": format!("Error: {message}"),
    })
}
