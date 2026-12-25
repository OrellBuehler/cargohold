use http::HeaderMap;

pub trait Header {
    fn header(&self, name: &str) -> Option<&str>;
}

impl Header for HeaderMap {
    fn header(&self, name: &str) -> Option<&str> {
        self.get(name)?.to_str().ok()
    }
}
