use bytes::Bytes;
use cargohold_contracts::{Error, Response, Result};
use http::{HeaderMap, HeaderName, StatusCode};

const LIMIT: usize = 16 * 1024 * 1024;

pub struct Answer {
    pub body: Bytes,
    pub headers: HeaderMap,
    pub status: StatusCode,
}

impl Answer {
    pub async fn read(response: Response) -> Result<Self> {
        let (parts, body) = response.into_parts();
        Ok(Self {
            body: body.collect(LIMIT).await?,
            headers: parts.headers,
            status: parts.status,
        })
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.body).unwrap_or_default()
    }

    pub fn header(&self, name: impl TryInto<HeaderName>) -> Option<&str> {
        header(&self.headers, name)
    }

    pub fn error(&self, provider: &str, code: Option<String>, message: Option<String>) -> Error {
        let status = self.status;
        let details = [code.clone(), message].into_iter().flatten();
        let details = details.collect::<Vec<_>>().join(": ");
        let text = format!("{provider} answered {status} {details}");
        let is_taken = [StatusCode::CONFLICT, StatusCode::PRECONDITION_FAILED].contains(&status);
        let error = match is_taken {
            true => Error::api(text, status).public(false),
            false => Error::internal(text),
        };
        match code {
            Some(code) => error.with_name(code),
            None => error,
        }
    }

    pub fn rejection(&self, error: Error) -> Error {
        let is_retried = [StatusCode::REQUEST_TIMEOUT, StatusCode::TOO_MANY_REQUESTS];
        match self.status.is_client_error() && !is_retried.contains(&self.status) {
            true => rejected(&error.name, self.status),
            false => error,
        }
    }
}

pub fn rejected(reason: &str, status: StatusCode) -> Error {
    Error::api(format!("Storage rejected the upload ({reason})."), status)
}

pub fn header(headers: &HeaderMap, name: impl TryInto<HeaderName>) -> Option<&str> {
    headers.get(name.try_into().ok()?)?.to_str().ok()
}
