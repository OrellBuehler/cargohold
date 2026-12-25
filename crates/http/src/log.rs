use std::{
    env,
    io::{IsTerminal, stderr},
};

use cargohold_contracts::{Error, LogLevel, Req};
use tracing::{debug, error, info, level_filters::LevelFilter, trace, warn};

pub fn log_to_stderr() {
    if env::var("DISABLE_LOGGING").is_ok_and(|value| value == "true") {
        return;
    }
    let level = env::var("LOG_LEVEL").ok();
    let level = level.and_then(|level| level.parse().ok());
    let _ = tracing_subscriber::fmt()
        .with_ansi(stderr().is_terminal())
        .with_max_level(level.unwrap_or(LevelFilter::INFO))
        .with_target(false)
        .with_writer(stderr)
        .try_init();
}

pub(crate) fn log_error(req: &Req, error: &Error) {
    let level = req.cms.config.logging_levels.get(&*error.name);
    let level = level.copied().unwrap_or(match &*error.name {
        "Forbidden" | "Locked" | "MissingFile" | "NotFound" | "ValidationError" => LogLevel::Info,
        _ => LogLevel::Error,
    });
    let (method, path) = (&req.method, req.uri.path());
    match level {
        LogLevel::Off => {}
        LogLevel::Trace => trace!(%method, path, "{error}"),
        LogLevel::Debug => debug!(%method, path, "{error}"),
        LogLevel::Info => info!(%method, path, "{}", error.message),
        LogLevel::Warn => warn!(%method, path, "{error}"),
        LogLevel::Error | LogLevel::Fatal => error!(%method, path, "{error}"),
    }
}
