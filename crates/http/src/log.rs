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
    let message = error.message.as_str();
    let error = with_causes(error);
    match level {
        LogLevel::Off => {}
        LogLevel::Trace => trace!(%method, path, "{error}"),
        LogLevel::Debug => debug!(%method, path, "{error}"),
        LogLevel::Info => info!(%method, path, "{message}"),
        LogLevel::Warn => warn!(%method, path, "{error}"),
        LogLevel::Error | LogLevel::Fatal => error!(%method, path, "{error}"),
    }
}

pub(crate) fn with_causes(error: &Error) -> String {
    let mut text = error.to_string();
    let mut cause = error
        .source
        .as_deref()
        .map(|cause| cause as &dyn std::error::Error);
    while let Some(error) = cause {
        let message = error.to_string();
        if !text.contains(&message) {
            text = format!("{text}: {message}");
        }
        cause = error.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_names_each_cause_once() {
        let inner = std::io::Error::other("the disk is full");
        let error = Error::from(std::io::Error::other(Outer(inner)));
        assert_eq!(with_causes(&error), "Error: cannot write: the disk is full");
    }

    #[derive(Debug)]
    struct Outer(std::io::Error);

    impl std::fmt::Display for Outer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("cannot write")
        }
    }

    impl std::error::Error for Outer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }
}
