use std::time::Duration;

use cargohold_contracts::Error;
use cargohold_files::{Client, Outbound};
use http::{
    HeaderMap, Method, StatusCode,
    header::{CONTENT_TYPE, HeaderValue, RETRY_AFTER},
};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, timeout},
};

use crate::{Dsn, outage::Outage};

const ANSWER_LIMIT: usize = 1024 * 1024;
const PAUSE: Duration = Duration::from_secs(60);
const QUEUE: usize = 100;
const STOP: Duration = Duration::from_secs(5);
const TIMEOUT: Duration = Duration::from_secs(30);

enum Message {
    Envelope(String),
    Flush(oneshot::Sender<()>),
}

#[derive(Clone, Debug)]
pub(crate) struct Sender {
    dsn: Dsn,
    queue: mpsc::Sender<Message>,
}

impl Sender {
    pub fn start(dsn: Dsn) -> Self {
        let (queue, messages) = mpsc::channel(QUEUE);
        tokio::spawn(deliver(dsn.clone(), messages));
        Self { dsn, queue }
    }

    pub fn send(&self, kind: &str, id: &str, item: &str) {
        let envelope = self.dsn.envelope(kind, id, item);
        let _ = self.queue.try_send(Message::Envelope(envelope));
    }

    pub async fn flush(&self) {
        let (done, is_done) = oneshot::channel();
        let flush = async {
            if self.queue.send(Message::Flush(done)).await.is_ok() {
                let _ = is_done.await;
            }
        };
        let _ = timeout(STOP, flush).await;
    }
}

fn pause(status: StatusCode, headers: &HeaderMap) -> Option<Duration> {
    let seconds = headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok()?.parse().ok());
    let seconds = seconds.map(Duration::from_secs);
    (status == StatusCode::TOO_MANY_REQUESTS).then(|| seconds.unwrap_or(PAUSE))
}

async fn deliver(dsn: Dsn, mut messages: mpsc::Receiver<Message>) {
    let client = Client::default();
    let outage = Outage::new("reports for Sentry");
    let mut paused = Instant::now();
    while let Some(message) = messages.recv().await {
        let envelope = match message {
            Message::Envelope(envelope) => envelope,
            Message::Flush(done) => {
                let _ = done.send(());
                continue;
            }
        };
        if Instant::now() < paused {
            continue;
        }
        let mut outbound = Outbound::new(Method::POST, dsn.url().clone());
        let kind = HeaderValue::from_static("application/x-sentry-envelope");
        outbound.headers.insert(CONTENT_TYPE, kind);
        if let Ok(value) = dsn.authorization().parse() {
            outbound.headers.insert("x-sentry-auth", value);
        }
        outbound.payload = envelope.into();
        let send = async {
            let (head, body) = client.send_once(&outbound).await?.into_parts();
            let body = body.collect(ANSWER_LIMIT).await?;
            Ok::<_, Error>(http::Response::from_parts(head, body))
        };
        let answer = timeout(TIMEOUT, send).await;
        let answer = answer.unwrap_or_else(|error| Err(error.into()));
        outage.observe(&answer);
        if let Ok(answer) = answer
            && let Some(pause) = pause(answer.status(), answer.headers())
        {
            paused = Instant::now() + pause;
        }
    }
}
