mod client;
mod metrics;
mod names;
mod process;

use std::{fs, path::Path, sync::Arc, time::Duration};

use cargohold_contracts::{REQUEST_ERROR, db::Database};
use cargohold_files::Client;
use http::HeaderMap;
use opentelemetry::{
    Context, InstrumentationScope, KeyValue, metrics::MeterProvider,
    propagation::TextMapPropagator, trace::TracerProvider,
};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_http::HeaderExtractor;
use opentelemetry_otlp::{
    ExporterBuildError, LogExporter, MetricExporter, Protocol, SpanExporter, WithExportConfig,
    WithHttpConfig,
};
use opentelemetry_sdk::{
    Resource, logs::SdkLoggerProvider, metrics::SdkMeterProvider,
    propagation::TraceContextPropagator, trace::SdkTracerProvider,
};
use tokio::task::spawn_blocking;
use tracing::{Level, Metadata, debug};
use tracing_subscriber::{Layer, filter::filter_fn};

use self::{client::Exporter, metrics::Metrics, names::Names};
use crate::{
    BoxedLayer,
    env::{is_exported, var},
    log,
};

const STOP: Duration = Duration::from_secs(5);
const UNSUPPORTED: [&str; 3] = ["CERTIFICATE", "CLIENT_CERTIFICATE", "CLIENT_KEY"];

pub fn remote_trace(headers: &HeaderMap) -> Context {
    TraceContextPropagator::new().extract(&HeaderExtractor(headers))
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Providers {
    logs: Option<SdkLoggerProvider>,
    metrics: Option<SdkMeterProvider>,
    traces: Option<SdkTracerProvider>,
}

impl Providers {
    pub fn from_env(problems: &mut Vec<String>) -> Self {
        let [has_traces, has_metrics, has_logs] =
            ["TRACES", "METRICS", "LOGS"].map(|signal| is_exported(signal, problems));
        if !has_traces && !has_metrics && !has_logs {
            return Self::default();
        }
        find_unsupported(problems);
        let client = Arc::new(Client::default());
        let resource = resource();
        let mut check = |error: ExporterBuildError| {
            problems.push(format!("OpenTelemetry is not complete: {error}"));
        };
        let traces = has_traces.then(|| {
            SpanExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .with_http_client(Exporter::new("TRACES", client.clone()))
                .build()
                .map_err(&mut check)
                .ok()
        });
        let metrics = has_metrics.then(|| {
            MetricExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .with_http_client(Exporter::new("METRICS", client.clone()))
                .build()
                .map_err(&mut check)
                .ok()
        });
        let logs = has_logs.then(|| {
            LogExporter::builder()
                .with_http()
                .with_protocol(Protocol::HttpBinary)
                .with_http_client(Exporter::new("LOGS", client.clone()))
                .build()
                .map_err(&mut check)
                .ok()
        });
        Self {
            traces: traces.flatten().map(|exporter| {
                SdkTracerProvider::builder()
                    .with_resource(resource.clone())
                    .with_batch_exporter(exporter)
                    .build()
            }),
            metrics: metrics.flatten().map(|exporter| {
                SdkMeterProvider::builder()
                    .with_resource(resource.clone())
                    .with_periodic_exporter(exporter)
                    .build()
            }),
            logs: logs.flatten().map(|exporter| {
                SdkLoggerProvider::builder()
                    .with_resource(resource.clone())
                    .with_batch_exporter(exporter)
                    .build()
            }),
        }
    }

    pub fn layers(&self) -> Vec<BoxedLayer> {
        let mut layers = Vec::new();
        if let Some(traces) = &self.traces {
            let layer = tracing_opentelemetry::layer()
                .with_tracer(traces.tracer_with_scope(scope()))
                .with_location(false)
                .with_target(false)
                .with_threads(false)
                .with_tracked_inactivity(false)
                .with_filter(filter_fn(is_traced));
            layers.push(layer.boxed());
            layers.push(Names.with_filter(filter_fn(is_traced)).boxed());
        }
        if let Some(metrics) = &self.metrics {
            let meter = metrics.meter_with_scope(scope());
            process::observe(&meter);
            let layer = Metrics::new(&meter).with_filter(filter_fn(metrics::is_measured));
            layers.push(layer.boxed());
        }
        if let Some(logs) = &self.logs {
            let layer = OpenTelemetryTracingBridge::new(logs)
                .with_filter(filter_fn(|metadata| {
                    metadata.is_event() && is_ours(metadata)
                }))
                .with_filter(log::level());
            layers.push(layer.boxed());
        }
        layers
    }

    pub fn watch(&self, db: &Arc<dyn Database>) {
        if let Some(metrics) = &self.metrics {
            metrics::observe_connections(&metrics.meter_with_scope(scope()), db);
        }
    }

    pub async fn stop(&self) {
        let providers = self.clone();
        let stop = move || {
            let stopped = [
                providers.traces.map(|it| it.shutdown_with_timeout(STOP)),
                providers.metrics.map(|it| it.shutdown_with_timeout(STOP)),
                providers.logs.map(|it| it.shutdown_with_timeout(STOP)),
            ];
            for error in stopped.into_iter().flatten().filter_map(Result::err) {
                debug!("OpenTelemetry did not stop in time: {error}");
            }
        };
        let _ = spawn_blocking(stop).await;
    }
}

fn scope() -> InstrumentationScope {
    InstrumentationScope::builder("cargohold")
        .with_version(env!("CARGO_PKG_VERSION"))
        .build()
}

fn is_ours(metadata: &Metadata<'_>) -> bool {
    !metadata.target().starts_with("opentelemetry")
}

fn is_traced(metadata: &Metadata<'_>) -> bool {
    let level = if metadata.is_span() {
        Level::INFO
    } else {
        Level::ERROR
    };
    let target = metadata.target();
    *metadata.level() <= level
        && is_ours(metadata)
        && target != REQUEST_ERROR
        && !target.starts_with("turso")
}

fn find_unsupported(problems: &mut Vec<String>) {
    for signal in ["", "TRACES_", "METRICS_", "LOGS_"] {
        let name = format!("OTEL_EXPORTER_OTLP_{signal}PROTOCOL");
        if let Some(protocol) = var(&name).filter(|protocol| protocol != "http/protobuf") {
            problems.push(format!(
                "{name}={protocol} is not supported, http/protobuf is used \
                 (collectors listen for it on port 4318)"
            ));
        }
        for name in UNSUPPORTED {
            let name = format!("OTEL_EXPORTER_OTLP_{signal}{name}");
            if var(&name).is_some() {
                problems.push(format!("{name} is not supported"));
            }
        }
    }
}

fn resource() -> Resource {
    let given = Resource::builder().build();
    let has = |name: &'static str| given.get(&name.into()).is_some();
    let mut own = Vec::new();
    let service = given.get(&"service.name".into());
    if service.is_none_or(|name| name.as_str().starts_with("unknown_service"))
        && let Ok(program) = std::env::current_exe()
    {
        let name = program.file_stem().unwrap_or_default().to_string_lossy();
        own.push(KeyValue::new("service.name", name.into_owned()));
    }
    let host = fs::read_to_string(Path::new("/proc/sys/kernel/hostname")).unwrap_or_default();
    for name in ["host.name", "service.instance.id"] {
        if !has(name) && !host.trim().is_empty() {
            own.push(KeyValue::new(name, host.trim().to_owned()));
        }
    }
    Resource::builder().with_attributes(own).build()
}
