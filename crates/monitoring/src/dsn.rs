use serde_json::json;
use url::Url;

#[derive(Clone, Debug)]
pub struct Dsn {
    dsn: String,
    key: String,
    url: Url,
}

impl Dsn {
    pub fn parse(dsn: &str) -> Option<Self> {
        let mut url = Url::parse(dsn).ok()?;
        let key = url.username().to_owned();
        let (folder, project) = url.path().trim_end_matches('/').rsplit_once('/')?;
        if key.is_empty() || project.is_empty() || !url.has_host() {
            return None;
        }
        let path = format!("{folder}/api/{project}/envelope/");
        url.set_username("").ok()?;
        url.set_password(None).ok()?;
        url.set_path(&path);
        Some(Self {
            dsn: dsn.into(),
            key,
            url,
        })
    }

    pub fn url(&self) -> &Url {
        &self.url
    }

    pub fn authorization(&self) -> String {
        format!(
            "Sentry sentry_version=7, sentry_client=cargohold/{}, sentry_key={}",
            env!("CARGO_PKG_VERSION"),
            self.key
        )
    }

    pub fn envelope(&self, kind: &str, id: &str, item: &str) -> String {
        let header = json!({ "dsn": self.dsn, "event_id": id });
        let item_header = json!({ "length": item.len(), "type": kind });
        format!("{header}\n{item_header}\n{item}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_go_to_the_project_in_the_dsn() {
        let url = |dsn: &str| Dsn::parse(dsn).map(|dsn| dsn.url.to_string());
        let dsn = "https://key@errors.example.com/some/folder/42";
        assert_eq!(Dsn::parse(dsn).unwrap().key, "key");
        assert_eq!(
            url(dsn).unwrap(),
            "https://errors.example.com/some/folder/api/42/envelope/"
        );
        let expected = "http://localhost:9000/api/1/envelope/";
        assert_eq!(url("http://key:old@localhost:9000/1").unwrap(), expected);
        assert_eq!(url("https://example.com/1"), None);
        assert_eq!(url("https://key@example.com"), None);
        assert_eq!(url("nothing"), None);
    }
}
