use std::{
    ops::Deref,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use cargohold_contracts::{Error, Result};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_postgres::{Client, Config, NoTls};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Pool {
    config: Config,
    idle: Arc<Mutex<Vec<Client>>>,
    permits: Arc<Semaphore>,
}

pub(crate) struct Connection {
    client: Option<Client>,
    idle: Arc<Mutex<Vec<Client>>>,
    permit: OwnedSemaphorePermit,
}

impl Pool {
    pub async fn connect(url: &str, max_connections: usize) -> Result<Self> {
        let mut config: Config = url.parse()?;
        if config.get_user().is_none() {
            let user = std::env::var("PGUSER")
                .or_else(|_| std::env::var("USER"))
                .map_err(|_| Error::internal("The database URL has no user."))?;
            config.user(user);
        }
        if config.get_connect_timeout().is_none() {
            config.connect_timeout(Duration::from_secs(10));
        }
        let pool = Self {
            config,
            idle: Arc::default(),
            permits: Arc::new(Semaphore::new(max_connections)),
        };
        pool.get().await?;
        Ok(pool)
    }

    pub async fn get(&self) -> Result<Connection> {
        let permit = self.permits.clone().acquire_owned().await?;
        let idle = std::iter::from_fn(|| lock(&self.idle).pop()).find(|client| !client.is_closed());
        let client = match idle {
            Some(client) => client,
            None => {
                let (client, connection) = self.config.connect(NoTls).await?;
                tokio::spawn(async move {
                    if let Err(error) = connection.await {
                        eprintln!("Lost a connection to Postgres: {error}");
                    }
                });
                client
            }
        };
        Ok(Connection {
            client: Some(client),
            idle: self.idle.clone(),
            permit,
        })
    }

    pub fn close(&self) {
        self.permits.close();
        lock(&self.idle).clear();
    }
}

impl Connection {
    pub fn discard(mut self) {
        self.client = None;
    }
}

impl Deref for Connection {
    type Target = Client;

    fn deref(&self) -> &Client {
        self.client
            .as_ref()
            .expect("a connection in use has a client")
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(client) = self.client.take()
            && !client.is_closed()
            && !self.permit.semaphore().is_closed()
        {
            lock(&self.idle).push(client);
        }
    }
}
