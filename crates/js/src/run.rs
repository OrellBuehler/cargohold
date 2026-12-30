use std::{
    process,
    time::{Duration, SystemTime},
};

use cargohold_contracts::{Error, Result, Value, document, json};

use crate::ErrorPart;

pub fn run<T>(work: impl FnOnce() -> T) -> T {
    work()
}

pub trait OrExit<T> {
    fn or_exit(self) -> T;
}

impl<T> OrExit<T> for Result<T> {
    fn or_exit(self) -> T {
        self.unwrap_or_else(|error| {
            eprintln!("{error}");
            process::exit(1);
        })
    }
}

pub trait NotPorted: Sized {
    fn not_ported<const N: usize>(self, settings: [&str; N]) -> Self {
        eprintln!(
            "This app does not start, because settings that protect it are not ported yet:\n- {}\n\
             Write them in Rust and remove `.not_ported(…)` behind them.",
            settings.join("\n- ")
        );
        process::exit(1);
    }
}

impl<T> NotPorted for T {}

pub async fn run_async<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    work.await
}

pub fn in_background(work: impl Future<Output = Result<()>> + Send + 'static) {
    tokio::spawn(async { log_error(work.await) });
}

pub fn log_error(result: Result<()>) {
    if let Err(error) = result {
        tracing::error!("{error}");
    }
}

pub fn now_ms() -> f64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    now.map_or(0.0, |time| time.as_millis() as f64)
}

pub async fn sleep(milliseconds: impl crate::Js) {
    tokio::time::sleep(duration(milliseconds)).await;
}

pub async fn within<T: Send + 'static>(
    milliseconds: impl crate::Js,
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<Option<T>> {
    let work = tokio::spawn(work);
    match tokio::time::timeout(duration(milliseconds), work).await {
        Ok(Ok(result)) => result.map(Some),
        Ok(Err(error)) => Err(Error::internal(error.to_string())),
        Err(_) => Ok(None),
    }
}

pub fn duration(milliseconds: impl crate::Js) -> Duration {
    let milliseconds = milliseconds.to_number().max(0.0);
    Duration::try_from_secs_f64(milliseconds / 1000.0).unwrap_or_default()
}

pub fn settled(result: Result<Option<Value>>) -> Value {
    match result {
        Ok(value) => {
            let mut settled = document! { "status": "fulfilled" };
            settled.extend(value.map(|value| ("value".into(), value)));
            settled.into()
        }
        Err(error) => json!({ "status": "rejected", "reason": error.error_cause() }),
    }
}
