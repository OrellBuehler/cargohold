use std::{env, sync::Arc, time::Duration};

use async_trait::async_trait;
use cargohold_contracts::{Database, Error, KvAdapter, KvStore, Result, Value, to_json};
use percent_encoding::percent_decode_str;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    sync::Mutex,
    time::timeout,
};
use url::Url;

use crate::net::{Stream, connect};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub struct RedisKv {
    key_prefix: String,
    url: Option<String>,
}

pub fn redis_kv() -> RedisKv {
    RedisKv {
        key_prefix: "payload-kv:".into(),
        url: None,
    }
}

impl RedisKv {
    pub fn key_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.key_prefix = prefix.into();
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
}

#[async_trait]
impl KvAdapter for RedisKv {
    fn name(&self) -> &str {
        "redis"
    }

    async fn connect(&self, _db: Arc<dyn Database>) -> Result<Arc<dyn KvStore>> {
        let url = self.url.clone().or_else(|| env::var("REDIS_URL").ok());
        let error = |message| Error::configuration("InvalidConfiguration", message);
        let url = url
            .filter(|url| !url.is_empty())
            .ok_or_else(|| error("The key-value store needs a Redis URL or REDIS_URL"))?;
        let url = Url::parse(&url)
            .ok()
            .filter(|url| ["redis", "rediss"].contains(&url.scheme()) && url.has_host())
            .ok_or_else(|| error("The Redis URL must look like redis://host:6379"))?;
        Ok(Arc::new(RedisStore {
            connection: Mutex::default(),
            prefix: self.key_prefix.clone(),
            url,
        }))
    }
}

struct RedisStore {
    connection: Mutex<Option<Connection>>,
    prefix: String,
    url: Url,
}

#[derive(Debug, PartialEq)]
enum Answer {
    Text(Vec<u8>),
    Number(i64),
    Nothing,
    List(Vec<Answer>),
    Error(String),
}

type Connection = BufReader<Box<dyn Stream>>;

async fn line(connection: &mut Connection) -> Result<String> {
    let mut line = String::new();
    connection.read_line(&mut line).await?;
    line.strip_suffix("\r\n")
        .map(String::from)
        .ok_or_else(|| Error::internal("Redis closed the connection"))
}

async fn read(connection: &mut Connection) -> Result<Answer> {
    let header = line(connection).await?;
    let (kind, rest) = header.split_at_checked(1).unwrap_or_default();
    Ok(match kind {
        "+" => Answer::Text(rest.into()),
        "-" => Answer::Error(rest.into()),
        ":" => Answer::Number(rest.parse()?),
        "$" => match u64::try_from(rest.parse::<i64>()?) {
            Err(_) => Answer::Nothing,
            Ok(length) => {
                let mut text = Vec::new();
                let read = (&mut *connection)
                    .take(length)
                    .read_to_end(&mut text)
                    .await?;
                if read as u64 != length || !line(connection).await?.is_empty() {
                    return Err(Error::internal("Redis sent an incomplete answer"));
                }
                Answer::Text(text)
            }
        },
        "*" => {
            let mut items = Vec::new();
            for _ in 0..rest.parse::<i64>()? {
                items.push(Box::pin(read(connection)).await?);
            }
            Answer::List(items)
        }
        _ => return Err(Error::internal("Redis sent an unknown answer")),
    })
}

async fn send(connection: &mut Connection, parts: &[&[u8]]) -> Result<Answer> {
    let mut command = format!("*{}\r\n", parts.len()).into_bytes();
    for part in parts {
        command.extend(format!("${}\r\n", part.len()).bytes());
        command.extend(*part);
        command.extend(b"\r\n");
    }
    let sending = async {
        connection.write_all(&command).await?;
        connection.flush().await?;
        read(connection).await
    };
    timeout(ANSWER_TIMEOUT, sending)
        .await
        .map_err(|_| Error::internal("Redis did not answer in time"))?
}

fn checked(answer: Answer) -> Result<Answer> {
    match answer {
        Answer::Error(message) => Err(Error::internal(format!("Redis: {message}"))),
        answer => Ok(answer),
    }
}

impl RedisStore {
    async fn open(&self) -> Result<Connection> {
        let host = self.url.host_str().unwrap_or_default();
        let port = self.url.port().unwrap_or(6379);
        let stream = connect(host, port, self.url.scheme() == "rediss").await?;
        let mut connection = BufReader::new(stream);
        let decode = |text| percent_decode_str(text).collect::<Vec<u8>>();
        if let Some(password) = self.url.password() {
            let user = decode(self.url.username());
            let password = decode(password);
            let mut command: Vec<&[u8]> = vec![b"AUTH", &user, &password];
            command.retain(|part| !part.is_empty());
            checked(send(&mut connection, &command).await?)?;
        }
        let database = self.url.path().trim_start_matches('/');
        if !["", "0"].contains(&database) {
            checked(send(&mut connection, &[b"SELECT", database.as_bytes()]).await?)?;
        }
        Ok(connection)
    }

    async fn command(&self, parts: &[&[u8]]) -> Result<Answer> {
        let mut slot = self.connection.lock().await;
        if let Some(mut connection) = slot.take()
            && let Ok(answer) = send(&mut connection, parts).await
        {
            *slot = Some(connection);
            return checked(answer);
        }
        let mut connection = self.open().await?;
        let answer = send(&mut connection, parts).await?;
        *slot = Some(connection);
        checked(answer)
    }

    fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    async fn stored_keys(&self) -> Result<Vec<String>> {
        let mut pattern = String::new();
        for character in self.prefix.chars() {
            if ['*', '?', '[', ']', '\\', '^'].contains(&character) {
                pattern.push('\\');
            }
            pattern.push(character);
        }
        pattern.push('*');
        let Answer::List(keys) = self.command(&[b"KEYS", pattern.as_bytes()]).await? else {
            return Ok(Vec::new());
        };
        let text = |key| match key {
            Answer::Text(key) => String::from_utf8(key).ok(),
            _ => None,
        };
        Ok(keys.into_iter().filter_map(text).collect())
    }
}

#[async_trait]
impl KvStore for RedisStore {
    async fn get(&self, key: &str) -> Result<Option<Value>> {
        match self.command(&[b"GET", self.key(key).as_bytes()]).await? {
            Answer::Text(json) => Ok(Some(serde_json::from_slice(&json)?)),
            _ => Ok(None),
        }
    }

    async fn set(&self, key: &str, value: Value) -> Result<()> {
        let json = to_json(&value)?;
        self.command(&[b"SET", self.key(key).as_bytes(), &json])
            .await?;
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        self.command(&[b"DEL", self.key(key).as_bytes()]).await?;
        Ok(())
    }

    async fn keys(&self) -> Result<Vec<String>> {
        let keys = self.stored_keys().await?;
        let bare = |key: String| key.strip_prefix(&self.prefix).map(String::from);
        Ok(keys.into_iter().filter_map(bare).collect())
    }

    async fn clear(&self) -> Result<()> {
        let keys = self.stored_keys().await?;
        for keys in keys.chunks(1000) {
            let mut command: Vec<&[u8]> = vec![b"DEL"];
            command.extend(keys.iter().map(|key| key.as_bytes()));
            self.command(&command).await?;
        }
        Ok(())
    }

    async fn has(&self, key: &str) -> Result<bool> {
        let key = self.key(key);
        let answer = self.command(&[b"EXISTS", key.as_bytes()]).await?;
        Ok(answer == Answer::Number(1))
    }
}
