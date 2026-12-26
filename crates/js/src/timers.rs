use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use cargohold_contracts::{Cms, IntoFunction, Result};

use crate::{
    Js, in_background,
    run::{duration, log_error},
};

#[derive(Default)]
struct Timers {
    last: i64,
    waiting: HashSet<i64>,
}

fn timers() -> MutexGuard<'static, Timers> {
    static TIMERS: LazyLock<Mutex<Timers>> = LazyLock::new(Mutex::default);
    TIMERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn new_timer() -> i64 {
    let mut timers = timers();
    timers.last += 1;
    let id = timers.last;
    timers.waiting.insert(id);
    id
}

pub fn set_timeout(
    milliseconds: impl Js,
    work: impl Future<Output = Result<()>> + Send + 'static,
) -> i64 {
    let (id, wait) = (new_timer(), duration(milliseconds));
    in_background(async move {
        tokio::time::sleep(wait).await;
        let is_waiting = timers().waiting.remove(&id);
        match is_waiting {
            true => work.await,
            false => Ok(()),
        }
    });
    id
}

pub fn set_interval<F>(milliseconds: impl Js, work: impl Fn() -> F + Send + 'static) -> i64
where
    F: Future<Output = Result<()>> + Send,
{
    let id = new_timer();
    let wait = duration(milliseconds).max(Duration::from_millis(1));
    in_background(async move {
        loop {
            tokio::time::sleep(wait).await;
            if !timers().waiting.contains(&id) {
                return Ok(());
            }
            log_error(work().await);
        }
    });
    id
}

pub fn clear_timer(id: impl Js) {
    if let Some(id) = id.to_json().and_then(|id| id.as_i64()) {
        timers().waiting.remove(&id);
    }
}

pub fn every<M>(
    milliseconds: impl Js,
    work: impl IntoFunction<Cms, (), M>,
) -> impl Fn(Cms) + Send + Sync + 'static {
    let (milliseconds, work) = (milliseconds.to_number(), work.into_function());
    move |cms: Cms| {
        let work = work.clone();
        set_interval(milliseconds, move || work.call(cms.clone()));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    };

    use cargohold_contracts::json;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn timers_run_until_they_are_cleared() {
        let runs = Arc::new(AtomicU32::new(0));
        let add = |count| {
            let runs = runs.clone();
            async move {
                runs.fetch_add(count, SeqCst);
                Ok(())
            }
        };
        let kept = set_timeout(10, add(1));
        let cleared = set_timeout(10, add(10));
        let again = {
            let runs = runs.clone();
            set_interval(100, move || {
                let runs = runs.clone();
                async move {
                    runs.fetch_add(100, SeqCst);
                    Ok(())
                }
            })
        };
        clear_timer(json!(cleared));
        clear_timer(None::<i64>);
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(runs.load(SeqCst), 201);
        clear_timer(again);
        clear_timer(kept);
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(runs.load(SeqCst), 201);
        let waiting = timers().waiting.clone();
        assert!(![kept, cleared, again].iter().any(|id| waiting.contains(id)));
    }
}
