use std::fmt;

use cargohold_contracts::{Error, Req, Result};

use crate::{Js, Query, SearchParams};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url(url::Url);

fn known<E>(address: std::result::Result<url::Url, E>) -> Result<Url> {
    let address = address.map_err(|_| Error::internal("Invalid URL").with_name("TypeError"))?;
    Ok(Url(address))
}

pub fn request_url(req: &Req) -> Result<Url> {
    let path = req.uri.path_and_query().map_or("/", |own| own.as_str());
    let header = |name: &str| req.headers.get(name)?.to_str().ok();
    let config = &req.cms.config;
    if !config.server_url.is_empty() {
        return Url::based(path, &config.server_url);
    }
    let scheme = req.uri.scheme_str().or_else(|| {
        let forwarded = header("x-forwarded-proto")?.split(',').next()?;
        Some(forwarded.trim())
    });
    let host = header("host").or_else(|| req.uri.authority().map(|own| own.as_str()));
    let (scheme, host) = (scheme.unwrap_or("http"), host.unwrap_or("localhost"));
    Url::new(format!("{scheme}://{host}{path}"))
}

impl Url {
    pub fn new(address: impl Js) -> Result<Self> {
        known(url::Url::parse(&address.to_text()))
    }

    pub fn based(address: impl Js, base: impl Js) -> Result<Self> {
        let base = Self::new(base)?;
        known(base.0.join(&address.to_text()))
    }

    pub fn is_known(address: impl Js) -> bool {
        Self::new(address).is_ok()
    }

    pub fn hash(&self) -> String {
        marked('#', self.0.fragment())
    }

    pub fn host(&self) -> String {
        match self.0.port() {
            Some(port) => format!("{}:{port}", self.hostname()),
            None => self.hostname(),
        }
    }

    pub fn hostname(&self) -> String {
        self.0.host_str().unwrap_or_default().into()
    }

    pub fn href(&self) -> String {
        self.0.to_string()
    }

    pub fn origin(&self) -> String {
        self.0.origin().ascii_serialization()
    }

    pub fn password(&self) -> String {
        self.0.password().unwrap_or_default().into()
    }

    pub fn pathname(&self) -> String {
        self.0.path().into()
    }

    pub fn port(&self) -> String {
        self.0
            .port()
            .map(|port| port.to_string())
            .unwrap_or_default()
    }

    pub fn protocol(&self) -> String {
        format!("{}:", self.0.scheme())
    }

    pub fn search(&self) -> String {
        marked('?', self.0.query())
    }

    pub fn username(&self) -> String {
        self.0.username().into()
    }

    pub fn set_hash(&mut self, hash: impl Js) {
        let hash = hash.to_text();
        let hash = hash.strip_prefix('#').unwrap_or(&hash);
        self.0.set_fragment((!hash.is_empty()).then_some(hash));
    }

    pub fn set_pathname(&mut self, path: impl Js) {
        self.0.set_path(&path.to_text());
    }

    pub fn set_search(&mut self, search: impl Js) {
        let search = search.to_text();
        let search = search.strip_prefix('?').unwrap_or(&search);
        self.0.set_query((!search.is_empty()).then_some(search));
    }

    fn change(&mut self, change: impl FnOnce(&mut SearchParams)) {
        let mut params = self.params();
        change(&mut params);
        self.set_search(params.to_string());
    }

    pub fn append_param(&mut self, name: impl Js, value: impl Js) {
        self.change(|params| params.append_param(name, value));
    }

    pub fn delete_param(&mut self, name: impl Js) {
        self.change(|params| params.delete(name));
    }

    pub fn set_param(&mut self, name: impl Js, value: impl Js) {
        self.change(|params| params.set(name, value));
    }
}

fn marked(mark: char, part: Option<&str>) -> String {
    match part {
        Some(part) if !part.is_empty() => format!("{mark}{part}"),
        _ => String::new(),
    }
}

impl fmt::Display for Url {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Query for Url {
    fn params(&self) -> SearchParams {
        self.0.query().unwrap_or_default().into()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use http::{HeaderMap, HeaderValue};

    use super::*;
    use crate::next::tests::request;

    #[tokio::test]
    async fn the_address_of_a_request_is_complete() {
        let request = request().await;
        let with = |uri: &str, headers: &[(&'static str, &'static str)]| {
            let headers: HeaderMap = headers
                .iter()
                .map(|(name, value)| (name.parse().unwrap(), HeaderValue::from_static(value)))
                .collect();
            request.with(|parts| {
                parts.uri = uri.parse().unwrap();
                parts.headers = Arc::new(headers);
            })
        };
        let host = ("host", "shop.example:3000");
        let address = |req: Req| request_url(&req).unwrap().to_string();
        assert_eq!(
            address(with("/api/a?b=c", &[host])),
            "http://shop.example:3000/api/a?b=c"
        );
        let proxy = ("x-forwarded-proto", "https, http");
        assert_eq!(
            address(with("/api", &[host, proxy])),
            "https://shop.example:3000/api"
        );
        assert_eq!(address(with("/", &[])), "http://localhost/");
        assert_eq!(
            address(with("https://a.example/x", &[])),
            "https://a.example/x"
        );
    }
}
