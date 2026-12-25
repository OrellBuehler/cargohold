use std::{
    future::poll_fn,
    task::Poll::{self, Pending, Ready},
};

use cargohold_contracts::{BoxFuture, Result};

pub async fn join_all<'a, T>(
    futures: impl IntoIterator<Item = BoxFuture<'a, Result<T>>>,
) -> Result<Vec<T>> {
    let mut futures: Vec<_> = futures.into_iter().map(Some).collect();
    let mut outputs: Vec<Option<T>> = futures.iter().map(|_| None).collect();
    poll_fn(|cx| -> Poll<Result<()>> {
        let mut is_done = true;
        for (slot, output) in futures.iter_mut().zip(&mut outputs) {
            let Some(future) = slot else { continue };
            match future.as_mut().poll(cx)? {
                Ready(value) => {
                    *output = Some(value);
                    *slot = None;
                }
                Pending => is_done = false,
            }
        }
        if is_done { Ready(Ok(())) } else { Pending }
    })
    .await?;
    Ok(outputs.into_iter().flatten().collect())
}

pub(crate) async fn tick() {
    let mut has_waited = false;
    poll_fn(|cx| {
        if has_waited {
            return Ready(());
        }
        has_waited = true;
        cx.waker().wake_by_ref();
        Pending
    })
    .await;
}

#[cfg(test)]
pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    for _ in 0..100_000 {
        if let Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
    panic!("not ready");
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use cargohold_contracts::Error;

    use super::*;

    #[test]
    fn neighbours_take_turns() {
        let log = Mutex::new(Vec::new());
        let work = |name: &'static str| -> BoxFuture<'_, Result<&'static str>> {
            let log = &log;
            Box::pin(async move {
                for step in 0..2 {
                    log.lock().unwrap().push(format!("{name}{step}"));
                    tick().await;
                }
                Ok(name)
            })
        };
        let names = block_on(join_all([work("a"), work("b")])).unwrap();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(*log.lock().unwrap(), ["a0", "b0", "a1", "b1"]);
    }

    #[test]
    fn the_first_error_wins() {
        let futures: [BoxFuture<'_, Result<()>>; 3] = [
            Box::pin(std::future::pending()),
            Box::pin(async {
                tick().await;
                Err(Error::internal("second"))
            }),
            Box::pin(async { Err(Error::internal("first")) }),
        ];
        assert_eq!(block_on(join_all(futures)).unwrap_err().message, "first");
    }
}
