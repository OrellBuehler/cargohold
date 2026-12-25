use std::{
    future::poll_fn,
    task::Poll::{Pending, Ready},
};

use cargohold_contracts::{BoxFuture, Value};

use crate::error::Result;

pub enum Step<'a> {
    Now(Result<Value>),
    Later(BoxFuture<'a, Result<Value>>),
}

impl Step<'_> {
    pub async fn settle(self) -> Result<Value> {
        match self {
            Self::Now(result) => result,
            Self::Later(future) => future.await,
        }
    }
}

pub fn gather<'a>(
    steps: impl Iterator<Item = Step<'a>>,
    build: impl FnOnce(Vec<Value>) -> Value + Send + 'a,
) -> Step<'a> {
    let mut values = Vec::with_capacity(steps.size_hint().0);
    let mut waiting = Vec::new();
    let mut failure = None;
    for (index, step) in steps.enumerate() {
        match step {
            Step::Now(Ok(value)) => values.push(value),
            Step::Now(Err(error)) => {
                failure = Some(error);
                break;
            }
            Step::Later(future) => {
                values.push(Value::Null);
                waiting.push((index, future));
            }
        }
    }
    if waiting.is_empty() {
        return Step::Now(match failure {
            Some(error) => Err(error),
            None => Ok(build(values)),
        });
    }
    Step::Later(Box::pin(async move {
        poll_fn(|cx| {
            waiting.retain_mut(|(index, future)| match future.as_mut().poll(cx) {
                Pending => true,
                Ready(result) => {
                    match result {
                        Ok(value) => values[*index] = value,
                        Err(error) => {
                            failure.get_or_insert(error);
                        }
                    }
                    false
                }
            });
            if waiting.is_empty() {
                Ready(())
            } else {
                Pending
            }
        })
        .await;
        match failure {
            Some(error) => Err(error),
            None => Ok(build(values)),
        }
    }))
}
