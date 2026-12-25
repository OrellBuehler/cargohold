use http::Method;
use serde::{Deserialize, Serialize, Serializer};

use crate::{Document, Function, IntoFunction, Req, Response};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub path: String,
    #[serde(serialize_with = "lowercase", deserialize_with = "crate::data::method")]
    pub method: Method,
    pub handler: Function<Req, Response>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disable_auth: bool,
    #[serde(default, skip_serializing_if = "Document::is_empty")]
    pub custom: Document,
}

fn lowercase<S: Serializer>(method: &Method, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&method.as_str().to_lowercase())
}

impl Endpoint {
    pub fn new<M>(
        method: Method,
        path: impl Into<String>,
        handler: impl IntoFunction<Req, Response, M>,
    ) -> Self {
        Self {
            path: path.into(),
            method,
            handler: handler.into_function(),
            disable_auth: false,
            custom: Document::new(),
        }
    }

    pub fn without_auth(mut self) -> Self {
        self.disable_auth = true;
        self
    }

    pub fn custom(mut self, custom: Document) -> Self {
        self.custom = custom;
        self
    }
}

macro_rules! methods {
    ($($function:ident $method:ident)+) => {
        impl Endpoint {
            $(pub fn $function<M>(
                path: impl Into<String>,
                handler: impl IntoFunction<Req, Response, M>,
            ) -> Self {
                Self::new(Method::$method, path, handler)
            })+
        }
    };
}

methods! {
    connect CONNECT
    delete DELETE
    get GET
    head HEAD
    options OPTIONS
    patch PATCH
    post POST
    put PUT
}
