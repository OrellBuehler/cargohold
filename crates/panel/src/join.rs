use std::{
    future::poll_fn,
    pin::{Pin, pin},
    task::{Context, Poll},
};

fn poll<T>(
    future: Pin<&mut impl Future<Output = T>>,
    output: &mut Option<T>,
    cx: &mut Context<'_>,
) {
    if output.is_none()
        && let Poll::Ready(value) = future.poll(cx)
    {
        *output = Some(value);
    }
}

pub(crate) async fn both<A, B>(
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
) -> (A, B) {
    let (mut first, mut second) = (pin!(first), pin!(second));
    let (mut a, mut b) = (None, None);
    poll_fn(|cx| {
        poll(first.as_mut(), &mut a, cx);
        poll(second.as_mut(), &mut b, cx);
        match (a.take(), b.take()) {
            (Some(a), Some(b)) => Poll::Ready((a, b)),
            waiting => {
                (a, b) = waiting;
                Poll::Pending
            }
        }
    })
    .await
}
