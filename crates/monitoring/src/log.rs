use std::{
    env,
    io::{IsTerminal, stderr},
};

use cargohold_contracts::PRINTED;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::{Layer, filter::filter_fn, fmt};

use crate::BoxedLayer;

const EXPORTS: [&str; 3] = ["Export.", "ExportError", "ExportFailed"];

pub(crate) fn level() -> LevelFilter {
    let level = env::var("LOG_LEVEL").ok();
    let level = level.and_then(|level| level.parse().ok());
    level.unwrap_or(LevelFilter::INFO)
}

pub(crate) fn layer() -> Option<BoxedLayer> {
    if env::var("DISABLE_LOGGING").is_ok_and(|value| value == "true") {
        return None;
    }
    let events = filter_fn(|metadata| {
        let is_export = metadata.target().starts_with("opentelemetry")
            && EXPORTS.iter().any(|name| metadata.name().contains(name));
        metadata.is_event() && metadata.target() != PRINTED && !is_export
    });
    let layer = fmt::layer()
        .with_ansi(stderr().is_terminal())
        .with_target(false)
        .with_writer(stderr)
        .with_filter(events)
        .with_filter(level());
    Some(layer.boxed())
}
