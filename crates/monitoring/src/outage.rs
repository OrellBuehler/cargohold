use std::sync::atomic::{AtomicBool, Ordering};

use cargohold_contracts::Error;
use http::Response;
use tracing::{info, warn};

#[derive(Debug)]
pub(crate) struct Outage {
    is_on: AtomicBool,
    data: String,
}

impl Outage {
    pub fn new(data: impl Into<String>) -> Self {
        Self {
            is_on: AtomicBool::new(false),
            data: data.into(),
        }
    }

    pub fn observe<T>(&self, answer: &Result<Response<T>, Error>) {
        let problem = match answer {
            Ok(answer) if answer.status().is_success() => None,
            Ok(answer) => Some(format!("it answered with status {}", answer.status())),
            Err(error) => Some(error.message.clone()),
        };
        let was_on = self.is_on.swap(problem.is_some(), Ordering::Relaxed);
        match problem {
            Some(problem) if !was_on => {
                warn!("{} cannot be sent: {problem}", self.data);
            }
            None if was_on => info!("{} are sent again", self.data),
            _ => {}
        }
    }
}
