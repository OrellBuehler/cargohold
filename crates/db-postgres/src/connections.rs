use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use cargohold_contracts::{Result, db::PoolStatus};
use tracing::warn;

use crate::pool::{Connection, Pool, lock};

pub(crate) struct Connections {
    primary: Pool,
    replicas: Vec<Pool>,
    next: AtomicUsize,
    last_write: Mutex<Option<Instant>>,
    after_write: Duration,
}

impl Connections {
    pub fn new(primary: Pool, replicas: Vec<Pool>, after_write: Duration) -> Self {
        Self {
            primary,
            replicas,
            next: AtomicUsize::new(0),
            last_write: Mutex::default(),
            after_write,
        }
    }

    pub async fn primary(&self) -> Result<Connection> {
        self.primary.get().await
    }

    pub async fn reader(&self) -> Result<Connection> {
        let has_written = || {
            let last_write = *lock(&self.last_write);
            last_write.is_some_and(|time| time.elapsed() < self.after_write)
        };
        if self.replicas.is_empty() || has_written() {
            return self.primary().await;
        }
        let next = self.next.fetch_add(1, Ordering::Relaxed);
        match self.replicas[next % self.replicas.len()].get().await {
            Ok(connection) => Ok(connection),
            Err(error) => {
                warn!("Reading from the primary, because a read replica failed: {error}");
                self.primary().await
            }
        }
    }

    pub fn written(&self) {
        if !self.replicas.is_empty() {
            *lock(&self.last_write) = Some(Instant::now());
        }
    }

    pub fn status(&self) -> PoolStatus {
        self.primary.status()
    }

    pub fn close(&self) {
        self.primary.close();
        self.replicas.iter().for_each(Pool::close);
    }
}
