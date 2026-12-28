use std::{any::Any, sync::Arc};

use http::Method;
use tracing::{
    Span,
    field::{Empty, display},
    info_span,
};

use crate::{Authenticate, Error, Operations};

pub mod spans {
    pub const FETCH: &str = "fetch";
    pub const JOB: &str = "job";
    pub const OPERATION: &str = "operation";
    pub const REQUEST: &str = "request";
    pub const STATEMENT: &str = "statement";
}

pub const PRINTED: &str = "cargohold::printed";
pub const REQUEST_ERROR: &str = "cargohold::request_error";

pub fn record_error(span: &Span, error: &Error) {
    span.record("error.type", &*error.name);
    if error.status.is_server_error() {
        span.record("otel.status_code", "ERROR");
        span.record("otel.status_description", display(error));
    }
}

pub fn fetch_span(
    method: &Method,
    scheme: &str,
    host: &str,
    port: Option<u16>,
    path: &str,
) -> Span {
    info_span!(
        spans::FETCH,
        otel.name = method.as_str(),
        otel.kind = "client",
        otel.status_code = Empty,
        otel.status_description = Empty,
        http.request.method = method.as_str(),
        http.response.status_code = Empty,
        server.address = host,
        server.port = port,
        url.scheme = scheme,
        url.path = path,
        error.type = Empty,
    )
}

pub fn statement_span<'a, O: AsRef<str>>(
    system: &'static str,
    text: Option<&str>,
    describe: impl FnOnce() -> (O, Option<&'a str>),
) -> Span {
    let span = info_span!(
        spans::STATEMENT,
        otel.name = Empty,
        otel.kind = "client",
        otel.status_code = Empty,
        otel.status_description = Empty,
        db.system.name = system,
        db.operation.name = Empty,
        db.collection.name = Empty,
        db.query.text = text,
        error.type = Empty,
    );
    if !span.is_disabled() {
        let (operation, target) = describe();
        let operation = operation.as_ref();
        span.record("db.operation.name", operation);
        span.record("db.collection.name", target);
        let name = [operation, target.unwrap_or_default()].join(" ");
        span.record("otel.name", name.trim_end());
    }
    span
}

pub struct Traced<T: ?Sized>(pub(crate) Arc<T>);

pub(crate) trait Target {
    fn target(&self) -> &str {
        ""
    }
}

impl Target for Authenticate {}

pub(crate) fn first_text<'a>(values: &[&'a dyn Any]) -> &'a str {
    let mut texts = values
        .iter()
        .filter_map(|value| value.downcast_ref::<String>());
    texts.next().map_or("", String::as_str)
}

impl Operations {
    pub fn traced(self) -> Self {
        Self {
            read: Arc::new(Traced(self.read)),
            write: Arc::new(Traced(self.write)),
            versions: Arc::new(Traced(self.versions)),
            globals: Arc::new(Traced(self.globals)),
            auth: Arc::new(Traced(self.auth)),
            jobs: Arc::new(Traced(self.jobs)),
            ..self
        }
    }
}
