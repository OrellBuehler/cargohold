use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use bytes::Bytes;
use cargohold_contracts::Error;
use cargohold_files::{Client, Outbound};
use http::{Request, Response};
use opentelemetry_http::{HttpClient, HttpError};
use tokio::{runtime::Handle, time::timeout};

use crate::{env::var, outage::Outage};

const ANSWER_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct Exporter {
    client: Arc<Client>,
    outage: Outage,
    runtime: Handle,
    timeout: Duration,
}

impl Exporter {
    pub fn new(signal: &str, client: Arc<Client>) -> Self {
        let timeout = var(&format!("OTEL_EXPORTER_OTLP_{signal}_TIMEOUT"))
            .or_else(|| var("OTEL_EXPORTER_OTLP_TIMEOUT"))
            .and_then(|timeout| timeout.parse().ok());
        Self {
            client,
            outage: Outage::new(format!("OpenTelemetry {}", signal.to_lowercase())),
            runtime: Handle::current(),
            timeout: Duration::from_millis(timeout.unwrap_or(10_000)),
        }
    }
}

#[async_trait]
impl HttpClient for Exporter {
    async fn send_bytes(&self, request: Request<Bytes>) -> Result<Response<Bytes>, HttpError> {
        let (head, body) = request.into_parts();
        let mut outbound = Outbound::new(head.method, head.uri.to_string().parse()?);
        outbound.headers = head.headers;
        outbound.payload = body.into();
        let client = self.client.clone();
        let work = async move {
            let (head, body) = client.send_once(&outbound).await?.into_parts();
            let body = body.collect(ANSWER_LIMIT).await?;
            Ok::<_, Error>(Response::from_parts(head, body))
        };
        let limit = self.timeout;
        let work = async move { timeout(limit, work).await };
        let answer = self.runtime.spawn(work).await?;
        let answer = answer.unwrap_or_else(|error| Err(error.into()));
        self.outage.observe(&answer);
        answer.map_err(|error| error.to_string().into())
    }
}
