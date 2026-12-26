use std::fmt;

use cargohold_contracts::{Error, Result};
use url::form_urlencoded;

use crate::{Js, OrNull, Query, SearchParams};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url(url::Url);

fn known<E>(address: std::result::Result<url::Url, E>) -> Result<Url> {
    let address = address.map_err(|_| Error::internal("Invalid URL").with_name("TypeError"))?;
    Ok(Url(address))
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

    pub fn params(&self) -> SearchParams {
        let query = self.0.query().unwrap_or_default();
        let mut params = SearchParams::default();
        for (name, value) in form_urlencoded::parse(query.as_bytes()) {
            params.append(&*name, &*value);
        }
        params
    }

    fn change(&mut self, change: impl FnOnce(&mut SearchParams)) {
        let mut params = self.params();
        change(&mut params);
        self.set_search(params.to_string());
    }

    pub fn append_param(&mut self, name: impl Js, value: impl Js) {
        self.change(|params| params.append(name, value));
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
    fn query_param(&self, name: &str) -> OrNull<String> {
        self.params().query_param(name)
    }
}
