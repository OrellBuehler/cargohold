use cargohold_contracts::{Document, Error, ScheduleOutcome};

pub trait ScheduleParts {
    fn schedule_error(&self) -> Option<&Error>;

    fn schedule_job(&self) -> Option<&Document>;

    fn schedule_status(&self) -> &'static str;
}

impl ScheduleParts for ScheduleOutcome {
    fn schedule_error(&self) -> Option<&Error> {
        match self {
            Self::Error(error) => Some(error),
            _ => None,
        }
    }

    fn schedule_job(&self) -> Option<&Document> {
        match self {
            Self::Success(job) => Some(job),
            _ => None,
        }
    }

    fn schedule_status(&self) -> &'static str {
        match self {
            Self::Error(_) => "error",
            Self::Success(_) => "success",
            Self::Skipped => "skipped",
        }
    }
}
