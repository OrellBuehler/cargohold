use std::{
    fmt,
    future::{Future, ready},
    pin::Pin,
    sync::Arc,
};

use serde::{Serialize, Serializer};

use crate::{Document, Error, Response, Result, Value, Where};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub struct Function<A, R>(Arc<dyn Fn(A) -> BoxFuture<'static, Result<R>> + Send + Sync>);

impl<A, R> Function<A, R> {
    pub fn new<M>(function: impl IntoFunction<A, R, M>) -> Self {
        function.into_function()
    }

    pub fn call(&self, args: A) -> BoxFuture<'static, Result<R>> {
        (self.0)(args)
    }
}

pub struct SyncFunction<A, R>(Arc<dyn Fn(A) -> R + Send + Sync>);

impl<A, R> SyncFunction<A, R> {
    pub fn new(function: impl Fn(A) -> R + Send + Sync + 'static) -> Self {
        Self(Arc::new(function))
    }

    pub fn call(&self, args: A) -> R {
        (self.0)(args)
    }
}

macro_rules! function_traits {
    ($($name:ident),+) => {
        $(
            impl<A, R> Clone for $name<A, R> {
                fn clone(&self) -> Self {
                    Self(self.0.clone())
                }
            }

            impl<A, R> fmt::Debug for $name<A, R> {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str(stringify!($name))
                }
            }

            impl<A, R> Serialize for $name<A, R> {
                fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                    serializer.collect_map([("$function", true)])
                }
            }
        )+
    };
}

function_traits!(Function, SyncFunction);

pub trait IntoFunction<A, R, M> {
    fn into_function(self) -> Function<A, R>;
}

pub struct Direct<O>(std::marker::PhantomData<O>);
pub struct Deferred<F>(std::marker::PhantomData<F>);
pub struct Ready;

impl<A, R> IntoFunction<A, R, Ready> for Function<A, R> {
    fn into_function(self) -> Function<A, R> {
        self
    }
}

impl<A, R, F, O> IntoFunction<A, R, Direct<O>> for F
where
    F: Fn(A) -> O + Send + Sync + 'static,
    O: IntoOutput<R>,
    R: Send + 'static,
{
    fn into_function(self) -> Function<A, R> {
        Function(Arc::new(move |args| {
            Box::pin(ready(self(args).into_output()))
        }))
    }
}

impl<A, R, F, O> IntoFunction<A, R, Deferred<O>> for F
where
    F: Fn(A) -> O + Send + Sync + 'static,
    O: Future + Send + 'static,
    O::Output: IntoOutput<R>,
{
    fn into_function(self) -> Function<A, R> {
        Function(Arc::new(move |args| {
            let future = self(args);
            Box::pin(async move { future.await.into_output() })
        }))
    }
}

pub trait IntoOutput<R> {
    fn into_output(self) -> Result<R>;
}

impl<R, T: IntoOutput<R>, E: Into<Error>> IntoOutput<R> for Result<T, E> {
    fn into_output(self) -> Result<R> {
        self.map_err(Into::into)?.into_output()
    }
}

macro_rules! outputs {
    ($($from:ty => $to:ty: |$value:pat_param| $convert:expr;)+) => {
        $(impl $crate::IntoOutput<$to> for $from {
            fn into_output(self) -> $crate::Result<$to> {
                match self {
                    $value => Ok($convert),
                }
            }
        })+
    };
}

pub(crate) use outputs;

#[derive(Clone, Debug, PartialEq)]
pub enum Access {
    Allow,
    Deny,
    Where(Where),
}

impl Access {
    pub fn is_denied(&self) -> bool {
        matches!(self, Self::Deny)
    }

    pub fn filter(self) -> Option<Where> {
        match self {
            Self::Where(filter) => Some(filter),
            Self::Allow | Self::Deny => None,
        }
    }
}

impl From<bool> for Access {
    fn from(allowed: bool) -> Self {
        if allowed { Self::Allow } else { Self::Deny }
    }
}

impl From<Where> for Access {
    fn from(filter: Where) -> Self {
        Self::Where(filter)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Validity {
    Valid,
    Invalid(String),
}

impl From<&str> for Validity {
    fn from(message: &str) -> Self {
        Self::Invalid(message.into())
    }
}

impl From<String> for Validity {
    fn from(message: String) -> Self {
        Self::Invalid(message)
    }
}

outputs! {
    () => (): |value| value;
    bool => bool: |value| value;
    bool => Access: |value| value.into();
    Where => Access: |value| value.into();
    Access => Access: |value| value;
    () => Option<Document>: |()| None;
    Document => Option<Document>: |value| Some(value);
    Option<Document> => Option<Document>: |value| value;
    Validity => Validity: |value| value;
    Option<String> => Validity: |message| message.map_or(Validity::Valid, Validity::Invalid);
    Value => Value: |value| value;
    String => Value: |value| value.into();
    &'static str => Value: |value| value.into();
    bool => Value: |value| value.into();
    i64 => Value: |value| value.into();
    f64 => Value: |value| crate::js_number(value);
    () => Option<Value>: |()| None;
    Option<Value> => Option<Value>: |value| value;
    Value => Option<Value>: |value| Some(value);
    String => Option<Value>: |value| Some(value.into());
    &'static str => Option<Value>: |value| Some(value.into());
    bool => Option<Value>: |value| Some(value.into());
    i64 => Option<Value>: |value| Some(value.into());
    f64 => Option<Value>: |value| Some(crate::js_number(value));
    String => String: |value| value;
    &'static str => String: |value| value.into();
    String => Option<String>: |value| Some(value);
    &'static str => Option<String>: |value| Some(value.into());
    Option<String> => Option<String>: |value| value;
    Response => Response: |value| value;
    Response => Option<Response>: |value| Some(value);
    Option<Response> => Option<Response>: |value| value;
    () => Option<Response>: |()| None;
    Where => Option<Where>: |value| Some(value);
    Option<Where> => Option<Where>: |value| value;
}

#[cfg(test)]
pub(crate) fn run<T>(future: impl Future<Output = T>) -> T {
    use std::task::{Context, Poll, Waker};

    match std::pin::pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("not ready"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{field, run};

    fn direct(user: Option<String>) -> Access {
        match user {
            Some(_) => Access::Allow,
            None => Access::Where(field("_status").equals("published")),
        }
    }

    async fn asynchronous(user: Option<String>) -> Result<bool> {
        Ok(user.is_some())
    }

    #[test]
    fn plain_async_and_closure_functions_are_accepted() {
        let expected = "ada".to_string();
        let functions: [Function<Option<String>, Access>; 6] = [
            Function::new(direct),
            Function::new(asynchronous),
            Function::new(|_| true),
            Function::new(|user: Option<String>| user.is_some()),
            Function::new(async |user: Option<String>| user.is_some()),
            Function::new(move |user: Option<String>| {
                let expected = expected.clone();
                async move { user == Some(expected) }
            }),
        ];
        for function in functions {
            assert_eq!(
                run(function.call(Some("ada".into()))).unwrap(),
                Access::Allow
            );
        }
        assert_eq!(
            run(Function::<_, Access>::new(direct).call(None)).unwrap(),
            Access::Where(field("_status").equals("published"))
        );
    }
}
