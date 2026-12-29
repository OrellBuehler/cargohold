use cargohold_contracts::{Body, Error, Response, Result, Value};
use http::{HeaderMap, HeaderValue, StatusCode, header::CONTENT_TYPE};

use crate::{Header, Js};

pub fn empty_response(status: StatusCode) -> Result<Response> {
    let mut response = Response::new(Body::Empty);
    *response.status_mut() = status;
    Ok(response)
}

pub fn text_response(status: StatusCode, text: impl Js) -> Result<Response> {
    let mut response = empty_response(status)?;
    let content_type = HeaderValue::from_static("text/plain;charset=UTF-8");
    response.headers_mut().insert(CONTENT_TYPE, content_type);
    *response.body_mut() = text.to_text().into_bytes().into();
    Ok(response)
}

pub fn bytes_response(status: StatusCode, bytes: impl Into<Body>) -> Result<Response> {
    let mut response = empty_response(status)?;
    *response.body_mut() = bytes.into();
    Ok(response)
}

#[derive(Debug, Default)]
pub struct Answer {
    pub value: Option<Value>,
    pub response: Option<Response>,
}

impl Answer {
    pub fn of(value: impl Into<Option<Value>>) -> Self {
        Self {
            value: value.into(),
            response: None,
        }
    }

    pub fn and(self, response: impl Into<Option<Response>>) -> Self {
        Self {
            response: response.into(),
            ..self
        }
    }
}

pub trait Answered {
    fn answered(self) -> Result<Response>;
}

impl Answered for Option<Response> {
    fn answered(self) -> Result<Response> {
        self.ok_or_else(|| Error::internal("The endpoint gave no response"))
    }
}

pub trait WithHeader {
    fn with_header(self, name: impl Js, value: impl Js) -> Self;
    fn with_headers(self, headers: &HeaderMap) -> Self;
}

impl WithHeader for Result<Response> {
    fn with_header(self, name: impl Js, value: impl Js) -> Self {
        let mut response = self?;
        response.headers_mut().set_header(name, value)?;
        Ok(response)
    }

    fn with_headers(self, headers: &HeaderMap) -> Self {
        let mut response = self?;
        let own = response.headers_mut();
        for name in headers.keys() {
            own.remove(name);
        }
        for (name, value) in headers {
            own.append(name, value.clone());
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headers;

    #[test]
    fn headers_replace_the_type_of_a_text() {
        let response = text_response(StatusCode::OK, "a,b")
            .with_header("Content-Type", "text/csv")
            .with_headers(&headers(cargohold_contracts::json!([["A", 1], ["a", 2]])).unwrap())
            .unwrap();
        assert_eq!(response.headers()[CONTENT_TYPE], "text/csv");
        assert_eq!(response.headers().get_all("a").iter().count(), 2);
    }
}
