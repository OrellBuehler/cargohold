mod backtrace;
mod sender;

use std::{
    collections::VecDeque,
    time::{SystemTime, UNIX_EPOCH},
};

use cargohold_contracts::{PRINTED, REQUEST_ERROR, spans};
use serde_json::{Map, Value, json};
use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
use tracing_subscriber::{
    Layer,
    filter::filter_fn,
    layer::Context,
    registry::{LookupSpan, SpanRef},
};

pub(crate) use self::sender::Sender;
use crate::{BoxedLayer, Dsn, env::var};

const MAX_BREADCRUMBS: usize = 100;
const MAX_CHILDREN: usize = 1000;

type Fields = Map<String, Value>;

pub(crate) fn from_env(problems: &mut Vec<String>) -> Option<(BoxedLayer, Sender)> {
    let dsn = var("SENTRY_DSN")?;
    let Some(dsn) = Dsn::parse(&dsn) else {
        problems.push("SENTRY_DSN is not valid, no errors are sent".into());
        return None;
    };
    let mut rate = |name: &str, default: f64| {
        let Some(text) = var(name) else {
            return default;
        };
        match text.parse() {
            Ok(rate) if (0.0..=1.0).contains(&rate) => rate,
            _ => {
                problems.push(format!("{name}={text} is not a number from 0 to 1"));
                default
            }
        }
    };
    let sample_rate = rate("SENTRY_SAMPLE_RATE", 1.0);
    let traces_sample_rate = rate("SENTRY_TRACES_SAMPLE_RATE", 0.0);
    let mut common = Fields::new();
    let environment = var("SENTRY_ENVIRONMENT").unwrap_or_else(|| "production".into());
    common.insert("environment".into(), environment.into());
    for (name, variable) in [
        ("release", "SENTRY_RELEASE"),
        ("server_name", "SENTRY_NAME"),
    ] {
        if let Some(value) = var(variable) {
            common.insert(name.into(), value.into());
        }
    }
    common.insert("platform".into(), "native".into());
    let sdk = json!({ "name": "cargohold", "version": env!("CARGO_PKG_VERSION") });
    common.insert("sdk".into(), sdk);
    let sender = Sender::start(dsn);
    let reporter = Reporter {
        common,
        sample_rate,
        sender: sender.clone(),
        traces_sample_rate,
    };
    let has_traces = traces_sample_rate > 0.0;
    let layer = reporter.with_filter(filter_fn(move |metadata| is_wanted(metadata, has_traces)));
    Some((layer.boxed(), sender))
}

fn is_wanted(metadata: &Metadata<'_>, has_traces: bool) -> bool {
    let target = metadata.target();
    if target.starts_with("opentelemetry") || target.starts_with("turso") {
        return false;
    }
    let is_root = [spans::REQUEST, spans::JOB].contains(&metadata.name());
    *metadata.level() <= Level::INFO && (metadata.is_event() || has_traces || is_root)
}

fn now() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs_f64()
}

fn random() -> u64 {
    getrandom::u64().unwrap_or_default()
}

fn is_sampled(rate: f64) -> bool {
    rate >= 1.0 || (rate > 0.0 && random() as f64 / u64::MAX as f64 <= rate)
}

fn span_id() -> String {
    format!("{:016x}", random())
}

fn long_id() -> String {
    format!("{:016x}{:016x}", random(), random())
}

#[cfg(feature = "otel")]
fn current_trace() -> Option<(String, String)> {
    use opentelemetry::trace::TraceContextExt;

    let context = opentelemetry::Context::current();
    let context = context.span().span_context().clone();
    let ids = || {
        (
            context.trace_id().to_string(),
            context.span_id().to_string(),
        )
    };
    context.is_valid().then(ids)
}

#[cfg(not(feature = "otel"))]
fn current_trace() -> Option<(String, String)> {
    None
}

#[derive(Default)]
struct Values(Fields);

impl Values {
    fn set(&mut self, field: &Field, value: impl Into<Value>) {
        self.0.insert(field.name().into(), value.into());
    }
}

impl Visit for Values {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.set(field, value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.set(field, value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.set(field, value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.set(field, value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.set(field, value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.set(field, format!("{value:?}"));
    }
}

struct Tracked {
    fields: Fields,
    id: String,
    started: f64,
    stopped: Option<f64>,
}

impl Tracked {
    fn text(&self, name: &str) -> &str {
        let text = self.fields.get(name).and_then(Value::as_str);
        text.unwrap_or_default()
    }

    fn name(&self, metadata: &Metadata<'_>) -> String {
        match self.text("otel.name") {
            "" => metadata.name().into(),
            name => name.into(),
        }
    }

    fn status_code(&self) -> Option<u64> {
        self.fields.get("http.response.status_code")?.as_u64()
    }

    fn status(&self) -> &'static str {
        match self.status_code() {
            Some(400) => "invalid_argument",
            Some(401) => "unauthenticated",
            Some(403) => "permission_denied",
            Some(404) => "not_found",
            Some(409) => "already_exists",
            Some(429) => "resource_exhausted",
            Some(400..500) => "invalid_argument",
            Some(500..) => "internal_error",
            _ if self.text("otel.status_code") == "ERROR" => "internal_error",
            _ if self.fields.contains_key("error.type") => "unknown_error",
            _ => "ok",
        }
    }

    fn data(&self) -> Fields {
        let fields = self.fields.iter();
        let fields = fields.filter(|(name, _)| !name.starts_with("otel."));
        fields
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }

    fn request(&self) -> Option<Value> {
        let method = self.fields.get("http.request.method")?;
        let host = self.text("server.address");
        let port = self.fields.get("server.port");
        let port = port.map(|port| format!(":{port}")).unwrap_or_default();
        let url = format!(
            "{}://{host}{port}{}",
            self.text("url.scheme"),
            self.text("url.path")
        );
        Some(json!({ "method": method, "url": url }))
    }

    fn context(&self, root: &Root, metadata: &Metadata<'_>) -> Value {
        json!({
            "op": operation_of(metadata),
            "span_id": self.id,
            "trace_id": root.trace,
        })
    }
}

fn operation_of(metadata: &Metadata<'_>) -> &'static str {
    match metadata.name() {
        spans::FETCH => "http.client",
        spans::JOB => "queue.process",
        spans::REQUEST => "http.server",
        spans::STATEMENT => "db",
        _ => "function",
    }
}

struct Root {
    breadcrumbs: VecDeque<Value>,
    children: Vec<Value>,
    error: Option<Fields>,
    is_sampled: bool,
    trace: String,
}

struct Reporter {
    common: Fields,
    sample_rate: f64,
    sender: Sender,
    traces_sample_rate: f64,
}

impl Reporter {
    fn send(&self, kind: &str, mut item: Fields) {
        let id = item.get("event_id").and_then(Value::as_str);
        let id = id.map_or_else(long_id, str::to_string);
        item.insert("event_id".into(), id.as_str().into());
        item.extend(self.common.clone());
        self.sender.send(kind, &id, &Value::from(item).to_string());
    }

    fn send_error<'a, S: LookupSpan<'a>>(&self, mut event: Fields, root: Option<&SpanRef<'a, S>>) {
        if !is_sampled(self.sample_rate) {
            return;
        }
        if let Some(span) = root {
            let extensions = span.extensions();
            if let (Some(root), Some(tracked)) =
                (extensions.get::<Root>(), extensions.get::<Tracked>())
            {
                add_root(&mut event, root, tracked, span.metadata());
            }
        }
        self.send("event", event);
    }
}

fn add_root(event: &mut Fields, root: &Root, tracked: &Tracked, metadata: &Metadata<'_>) {
    event.insert("transaction".into(), tracked.name(metadata).into());
    let mut contexts = match event.remove("contexts") {
        Some(Value::Object(contexts)) => contexts,
        _ => Fields::new(),
    };
    contexts.insert("trace".into(), tracked.context(root, metadata));
    if let Some(status) = tracked.status_code() {
        contexts.insert("response".into(), json!({ "status_code": status }));
    }
    event.insert("contexts".into(), contexts.into());
    if let Some(request) = tracked.request() {
        event.insert("request".into(), request);
    }
    if !root.breadcrumbs.is_empty() {
        event.insert("breadcrumbs".into(), json!({ "values": root.breadcrumbs }));
    }
}

fn pattern(text: &str) -> String {
    let words = text.split_whitespace().map(|word| {
        if word.contains(|letter: char| letter.is_ascii_digit()) {
            "#"
        } else {
            word
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn error_event(metadata: &Metadata<'_>, mut fields: Fields) -> Fields {
    let mut take = |name: &str| match fields.remove(name) {
        Some(Value::String(text)) => Some(text),
        other => other.map(|value| value.to_string()),
    };
    let message = take("message").unwrap_or_default();
    let trace = take("exception.stacktrace");
    let mut kind = take("exception.type");
    let mut value = take("exception.message");
    let place = take("code.location");
    let captured = take("sentry.context").and_then(|text| serde_json::from_str(&text).ok());
    let id = take("sentry.event_id");
    let target = metadata.target();
    if target == REQUEST_ERROR
        && let Some((name, text)) = message.split_once(": ")
    {
        kind = Some(name.into());
        value = Some(text.into());
    }
    let mut event = Fields::new();
    event.insert("timestamp".into(), now().into());
    if target != REQUEST_ERROR && target != PRINTED {
        event.insert("logger".into(), target.into());
    }
    let is_panic = trace.is_some();
    event.insert(
        "level".into(),
        if is_panic { "fatal" } else { "error" }.into(),
    );
    if let Some(kind) = kind {
        let value = value.unwrap_or(message);
        let cause = place.unwrap_or_else(|| pattern(&value));
        event.insert("fingerprint".into(), json!([kind, cause]));
        let mut exception = json!({
            "mechanism": { "handled": !is_panic, "type": if is_panic { "panic" } else { "generic" } },
            "type": kind,
            "value": value,
        });
        if let Some(trace) = trace {
            exception["stacktrace"] = json!({ "frames": backtrace::frames(&trace) });
        }
        event.insert("exception".into(), json!({ "values": [exception] }));
    } else {
        event.insert("fingerprint".into(), json!([target, pattern(&message)]));
        event.insert("message".into(), message.into());
    }
    if !fields.is_empty() {
        event.insert("extra".into(), fields.into());
    }
    let captured: Fields = captured.unwrap_or_default();
    event.extend(captured.into_iter().filter(|(_, value)| !value.is_null()));
    event.extend(id.map(|id| ("event_id".into(), id.into())));
    event
}

fn breadcrumb(metadata: &Metadata<'_>, mut fields: Fields) -> Value {
    let message = fields.remove("message");
    let own = fields.remove("sentry.breadcrumb");
    let own = own.and_then(|own| serde_json::from_str::<Fields>(own.as_str()?).ok());
    if let Some(mut own) = own {
        own.entry("level").or_insert("info".into());
        own.entry("timestamp").or_insert(now().into());
        return own.into();
    }
    let level = if *metadata.level() == Level::WARN {
        "warning"
    } else {
        "info"
    };
    json!({
        "category": metadata.target(),
        "data": fields,
        "level": level,
        "message": message,
        "timestamp": now(),
    })
}

impl<S> Layer<S> for Reporter
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };
        let mut values = Values::default();
        attributes.record(&mut values);
        let is_root = span.parent().is_none();
        let mut extensions = span.extensions_mut();
        if is_root {
            extensions.insert(Root {
                breadcrumbs: VecDeque::new(),
                children: Vec::new(),
                error: None,
                is_sampled: span.name() != spans::STATEMENT && is_sampled(self.traces_sample_rate),
                trace: long_id(),
            });
        }
        extensions.insert(Tracked {
            fields: values.0,
            id: span_id(),
            started: now(),
            stopped: None,
        });
    }

    fn on_record(&self, id: &Id, record: &Record<'_>, context: Context<'_, S>) {
        let mut values = Values::default();
        record.record(&mut values);
        if let Some(span) = context.span(id)
            && let Some(tracked) = span.extensions_mut().get_mut::<Tracked>()
        {
            tracked.fields.extend(values.0);
        }
    }

    fn on_enter(&self, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };
        let mut extensions = span.extensions_mut();
        if let Some(root) = extensions.get_mut::<Root>()
            && let Some((trace, span)) = current_trace()
        {
            root.trace = trace;
            if let Some(tracked) = extensions.get_mut::<Tracked>() {
                tracked.id = span;
            }
        }
    }

    fn on_exit(&self, id: &Id, context: Context<'_, S>) {
        if let Some(span) = context.span(id)
            && let Some(tracked) = span.extensions_mut().get_mut::<Tracked>()
        {
            tracked.stopped = Some(now());
        }
    }

    fn on_event(&self, event: &Event<'_>, context: Context<'_, S>) {
        let metadata = event.metadata();
        let mut values = Values::default();
        event.record(&mut values);
        let root = context.event_scope(event);
        let root = root.and_then(|scope| scope.from_root().next());
        let is_captured = values.0.contains_key("sentry.event_id");
        if *metadata.level() == Level::ERROR || is_captured {
            let event = error_event(metadata, values.0);
            if metadata.target() == REQUEST_ERROR
                && let Some(span) = &root
                && let Some(root) = span.extensions_mut().get_mut::<Root>()
            {
                root.error = Some(event);
                return;
            }
            self.send_error(event, root.as_ref());
        } else if let Some(span) = root
            && let Some(root) = span.extensions_mut().get_mut::<Root>()
        {
            if root.breadcrumbs.len() == MAX_BREADCRUMBS {
                root.breadcrumbs.pop_front();
            }
            root.breadcrumbs.push_back(breadcrumb(metadata, values.0));
        }
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        let Some(span) = context.span(&id) else {
            return;
        };
        let metadata = span.metadata();
        let error = {
            let mut extensions = span.extensions_mut();
            let error = extensions
                .get_mut::<Root>()
                .and_then(|root| root.error.take());
            let is_new = extensions.get_mut::<Tracked>().is_some_and(|tracked| {
                let is_reported = tracked.fields.remove("error.reported");
                is_reported.is_none() && tracked.status_code().is_none_or(|status| status >= 500)
            });
            error.filter(|_| is_new)
        };
        if let Some(error) = error {
            self.send_error(error, Some(&span));
        }
        let root = span.extensions_mut().remove::<Root>();
        let Some(tracked) = span.extensions_mut().remove::<Tracked>() else {
            return;
        };
        let stopped = tracked.stopped.unwrap_or_else(now);
        if let Some(root) = root {
            if !root.is_sampled {
                return;
            }
            let mut transaction = Fields::new();
            transaction.insert("start_timestamp".into(), tracked.started.into());
            transaction.insert("timestamp".into(), stopped.into());
            add_root(&mut transaction, &root, &tracked, metadata);
            transaction.insert("type".into(), "transaction".into());
            transaction.insert("transaction_info".into(), json!({ "source": "route" }));
            let trace = &mut transaction["contexts"]["trace"];
            trace["data"] = tracked.data().into();
            trace["status"] = tracked.status().into();
            transaction.insert("spans".into(), root.children.into());
            self.send("transaction", transaction);
            return;
        }
        let parent = span.parent();
        let parent = parent.and_then(|span| Some(span.extensions().get::<Tracked>()?.id.clone()));
        let Some(top) = span.scope().from_root().next() else {
            return;
        };
        let mut extensions = top.extensions_mut();
        let Some(root) = extensions.get_mut::<Root>() else {
            return;
        };
        if !root.is_sampled || root.children.len() == MAX_CHILDREN {
            return;
        }
        let description = match tracked.text("db.query.text") {
            "" => tracked.name(metadata),
            text => text.into(),
        };
        root.children.push(json!({
            "data": tracked.data(),
            "description": description,
            "op": operation_of(metadata),
            "parent_span_id": parent,
            "span_id": tracked.id,
            "start_timestamp": tracked.started,
            "status": tracked.status(),
            "timestamp": stopped,
            "trace_id": root.trace,
        }));
    }
}
