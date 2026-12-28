use std::thread;

use cargohold_contracts::{Error, Req, Response, record_error, spans};
use http::{Method, StatusCode, header::USER_AGENT};
use tracing::{Span, field::Empty, info_span};

const METHODS: [Method; 9] = [
    Method::CONNECT,
    Method::DELETE,
    Method::GET,
    Method::HEAD,
    Method::OPTIONS,
    Method::PATCH,
    Method::POST,
    Method::PUT,
    Method::TRACE,
];

fn method(method: &Method) -> &'static str {
    let known = METHODS.iter().position(|known| known == method);
    known.map_or("_OTHER", |index| METHODS[index].as_str())
}

pub(crate) fn request_span(req: &Req) -> Span {
    let method = method(&req.method);
    info_span!(
        spans::REQUEST,
        otel.name = method,
        otel.kind = "server",
        otel.status_code = Empty,
        otel.status_description = Empty,
        http.request.method = method,
        http.response.status_code = Empty,
        http.route = Empty,
        url.scheme = req.uri.scheme_str(),
        url.path = req.uri.path(),
        server.address = req.uri.host(),
        server.port = req.uri.port_u16(),
        user_agent.original = req.headers.get(USER_AGENT).and_then(|name| name.to_str().ok()),
        error.type = Empty,
        error.reported = Empty,
    )
}

pub(crate) struct PanicWatch<'a>(pub &'a Span);

impl Drop for PanicWatch<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.record("error.type", "panic");
            self.0.record("http.response.status_code", 500);
            self.0.record("otel.status_code", "ERROR");
        }
    }
}

pub(crate) fn set_route(req: &Req, route: impl FnOnce() -> String) {
    let span = Span::current();
    if !span.is_disabled() {
        let route = route();
        span.record("otel.name", format!("{} {route}", method(&req.method)));
        span.record("http.route", route);
    }
}

pub(crate) fn set_error(error: &Error) {
    if error.status.is_server_error() {
        record_error(&Span::current(), error);
    }
}

pub(crate) fn set_response(span: &Span, response: &Response) {
    let status = response.status();
    span.record("http.response.status_code", status.as_u16());
    if status >= StatusCode::INTERNAL_SERVER_ERROR {
        span.record("otel.status_code", "ERROR");
    }
}
