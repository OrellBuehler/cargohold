use std::time::{Duration, SystemTime};

pub fn run<T>(work: impl FnOnce() -> T) -> T {
    work()
}

pub async fn run_async<T>(
    work: impl Future<Output = cargohold_contracts::Result<T>>,
) -> cargohold_contracts::Result<T> {
    work.await
}

pub fn in_background(work: impl Future<Output = cargohold_contracts::Result<()>> + Send + 'static) {
    tokio::spawn(async {
        if let Err(error) = work.await {
            tracing::error!("{error}");
        }
    });
}

pub fn now_ms() -> f64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    now.map_or(0.0, |time| time.as_millis() as f64)
}

pub async fn sleep(milliseconds: impl crate::Js) {
    let milliseconds = milliseconds.to_number().max(0.0);
    let duration = Duration::try_from_secs_f64(milliseconds / 1000.0);
    tokio::time::sleep(duration.unwrap_or_default()).await;
}
