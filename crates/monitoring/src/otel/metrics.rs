use std::{fmt, sync::Arc, time::Instant};

use cargohold_contracts::{db::Database, spans};
use opentelemetry::{
    KeyValue, Value,
    metrics::{Histogram, Meter, UpDownCounter},
};
use tracing::{
    Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
use tracing_subscriber::{
    Layer,
    layer::Context,
    registry::{LookupSpan, SpanRef},
};

const LONG: &[f64] = &[
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];
const SHORT: &[f64] = &[0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0];
const JOB: &[f64] = &[
    0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0, 30.0, 60.0, 300.0, 900.0, 3600.0,
];

struct Measured {
    span: &'static str,
    metric: &'static str,
    description: &'static str,
    boundaries: &'static [f64],
    attributes: &'static [&'static str],
}

const MEASURED: [Measured; 5] = [
    Measured {
        span: spans::REQUEST,
        metric: "http.server.request.duration",
        description: "Duration of HTTP server requests.",
        boundaries: LONG,
        attributes: &[
            "error.type",
            "http.request.method",
            "http.response.status_code",
            "http.route",
            "url.scheme",
        ],
    },
    Measured {
        span: spans::OPERATION,
        metric: "cargohold.operation.duration",
        description: "Duration of operations on collections and globals.",
        boundaries: LONG,
        attributes: &["cargohold.operation", "cargohold.target", "error.type"],
    },
    Measured {
        span: spans::STATEMENT,
        metric: "db.client.operation.duration",
        description: "Duration of database client operations.",
        boundaries: SHORT,
        attributes: &[
            "db.collection.name",
            "db.operation.name",
            "db.system.name",
            "error.type",
        ],
    },
    Measured {
        span: spans::JOB,
        metric: "cargohold.job.duration",
        description: "Duration of background jobs.",
        boundaries: JOB,
        attributes: &[
            "cargohold.job.name",
            "cargohold.job.outcome",
            "cargohold.job.queue",
            "error.type",
        ],
    },
    Measured {
        span: spans::FETCH,
        metric: "http.client.request.duration",
        description: "Duration of HTTP client requests.",
        boundaries: LONG,
        attributes: &[
            "error.type",
            "http.request.method",
            "http.response.status_code",
            "server.address",
            "server.port",
        ],
    },
];

fn position(metadata: &Metadata<'_>) -> Option<usize> {
    MEASURED
        .iter()
        .position(|measured| measured.span == metadata.name())
}

pub(crate) fn is_measured(metadata: &Metadata<'_>) -> bool {
    metadata.is_span() && metadata.target().starts_with("cargohold") && position(metadata).is_some()
}

struct Running {
    values: Values,
    started: Instant,
    stopped: Option<Instant>,
}

struct Values {
    attributes: &'static [&'static str],
    found: Vec<KeyValue>,
}

impl Values {
    fn set(&mut self, field: &Field, value: impl Into<Value>) {
        let Some(name) = self.attributes.iter().find(|name| **name == field.name()) else {
            return;
        };
        self.found.retain(|found| found.key.as_str() != *name);
        self.found.push(KeyValue::new(*name, value));
    }
}

impl Visit for Values {
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.set(field, value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.set(field, i64::try_from(value).unwrap_or(i64::MAX));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.set(field, value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if self.attributes.contains(&field.name()) {
            self.set(field, format!("{value:?}"));
        }
    }
}

pub(crate) struct Metrics {
    active: UpDownCounter<i64>,
    durations: [Histogram<f64>; MEASURED.len()],
}

impl Metrics {
    pub fn new(meter: &Meter) -> Self {
        Self {
            active: meter
                .i64_up_down_counter("http.server.active_requests")
                .with_description("Number of active HTTP server requests.")
                .with_unit("{request}")
                .build(),
            durations: MEASURED.map(|measured| {
                meter
                    .f64_histogram(measured.metric)
                    .with_description(measured.description)
                    .with_unit("s")
                    .with_boundaries(measured.boundaries.to_vec())
                    .build()
            }),
        }
    }

    fn count(&self, metadata: &Metadata<'_>, found: &[KeyValue], change: i64) {
        if metadata.name() == spans::REQUEST {
            let names = ["http.request.method", "url.scheme"];
            let found = found.iter();
            let attributes = found.filter(|found| names.contains(&found.key.as_str()));
            self.active
                .add(change, &attributes.cloned().collect::<Vec<_>>());
        }
    }
}

impl<S> Layer<S> for Metrics
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let metadata = attributes.metadata();
        let (Some(span), Some(index)) = (context.span(id), position(metadata)) else {
            return;
        };
        let mut values = Values {
            attributes: MEASURED[index].attributes,
            found: Vec::new(),
        };
        attributes.record(&mut values);
        self.count(metadata, &values.found, 1);
        span.extensions_mut().insert(Running {
            values,
            started: Instant::now(),
            stopped: None,
        });
    }

    fn on_record(&self, id: &Id, record: &Record<'_>, context: Context<'_, S>) {
        if let Some(span) = context.span(id)
            && let Some(running) = span.extensions_mut().get_mut::<Running>()
        {
            record.record(&mut running.values);
        }
    }

    fn on_exit(&self, id: &Id, context: Context<'_, S>) {
        if let Some(span) = context.span(id)
            && let Some(running) = span.extensions_mut().get_mut::<Running>()
        {
            running.stopped = Some(Instant::now());
        }
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        let take = |span: SpanRef<'_, S>| {
            let running = span.extensions_mut().remove::<Running>()?;
            Some((running, span.metadata()))
        };
        let Some((running, metadata)) = context.span(&id).and_then(take) else {
            return;
        };
        let Running {
            values,
            started,
            stopped,
        } = running;
        self.count(metadata, &values.found, -1);
        if let Some(index) = position(metadata) {
            let duration = stopped.unwrap_or_else(Instant::now) - started;
            self.durations[index].record(duration.as_secs_f64(), &values.found);
        }
    }
}

pub(crate) fn observe_connections(meter: &Meter, db: &Arc<dyn Database>) {
    let watched = db.clone();
    meter
        .i64_observable_up_down_counter("db.client.connection.count")
        .with_description("The number of connections that are currently in the given state.")
        .with_unit("{connection}")
        .with_callback(move |observer| {
            let Some(pool) = watched.pool() else {
                return;
            };
            for (state, count) in [("idle", pool.idle), ("used", pool.used)] {
                let count = i64::try_from(count).unwrap_or(i64::MAX);
                observer.observe(count, &[KeyValue::new("db.client.connection.state", state)]);
            }
        })
        .build();
    let watched = db.clone();
    meter
        .i64_observable_up_down_counter("db.client.connection.max")
        .with_description("The maximum number of open connections allowed.")
        .with_unit("{connection}")
        .with_callback(move |observer| {
            if let Some(pool) = watched.pool() {
                observer.observe(i64::try_from(pool.max).unwrap_or(i64::MAX), &[]);
            }
        })
        .build();
}
