use std::sync::Arc;

use cargohold_contracts::{Error, json};
use tokio::sync::watch;

use crate::WithParts;

#[derive(Clone, Debug, Default)]
pub struct Aborter(Arc<watch::Sender<bool>>);

impl Aborter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn abort(&self) {
        self.0.send_replace(true);
    }

    pub fn is_aborted(&self) -> bool {
        *self.0.borrow()
    }

    pub(crate) async fn aborted(&self) {
        let _ = self.0.subscribe().wait_for(|is_aborted| *is_aborted).await;
    }
}

pub(crate) fn aborted() -> Error {
    Error::internal("This operation was aborted")
        .with_name("AbortError")
        .with_parts(json!({ "code": 20 }))
}

pub(crate) fn timed_out() -> Error {
    Error::internal("The operation was aborted due to timeout")
        .with_name("TimeoutError")
        .with_parts(json!({ "code": 23 }))
}
