use std::time::{Duration, SystemTime};

use cargohold_contracts::{Result, Value, document, json};

pub fn run<T>(work: impl FnOnce() -> T) -> T {
    work()
}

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
        Err(error) => json!({
            "status": "rejected",
            "reason": {
                "name": error.name,
                "message": error.message,
                "status": error.status.as_u16(),
                "data": error.data,
            },
        }),
    }
}
