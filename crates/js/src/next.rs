use std::env;

use cargohold_contracts::{Error, Outcome, Req, Result, Value, json};
use tokio::runtime::Handle;

use crate::{Fetch, Js, fetch};

const TIMEOUT: u32 = 5_000;

pub fn revalidate_path<'r>(req: impl Into<Option<&'r Req>>, path: impl Js) {
    changed(req.into(), json!({ "path": path.to_text() }));
}

pub fn revalidate_path_as<'r>(req: impl Into<Option<&'r Req>>, path: impl Js, kind: impl Js) {
    let change = json!({ "path": path.to_text(), "type": kind.to_json() });
    changed(req.into(), change);
}

pub fn revalidate_tag<'r>(req: impl Into<Option<&'r Req>>, tag: impl Js) {
    changed(req.into(), json!({ "tag": tag.to_text() }));
}

pub fn revalidate_tag_as<'r>(req: impl Into<Option<&'r Req>>, tag: impl Js, profile: impl Js) {
    let change = json!({ "tag": tag.to_text(), "profile": profile.to_json() });
    changed(req.into(), change);
}

fn changed(req: Option<&Req>, change: Value) {
    match change["path"].as_str() {
        Some(path) => tracing::info!("The page {path} changed"),
        None => tracing::info!("The pages with the tag {} changed", change["tag"].to_text()),
    }
    let variable = |name| env::var(name).ok().filter(|value| !value.is_empty());
    if let Some(url) = variable("REVALIDATE_URL") {
        let secret = variable("REVALIDATE_SECRET");
        let message = Message {
            url,
            secret,
            change,
        };
        message.send_after(req);
    }
}

struct Message {
    url: String,
    secret: Option<String>,
    change: Value,
}

impl Message {
    fn send_after(self, req: Option<&Req>) {
        let waiting = Waiting(Some(self));
        if let Some(req) = req {
            req.after_transaction(|outcome| waiting.end(outcome));
        }
    }

    async fn send(self) {
        if let Err(error) = self.request().await {
            tracing::error!("The website did not learn that {}: {error}", self.change);
        }
    }

    async fn request(&self) -> Result<()> {
        let mut request = Fetch::new(&self.url)
            .method("POST")
            .set("content-type", "application/json")
            .body(self.change.to_string())
            .timeout(TIMEOUT);
        if let Some(secret) = &self.secret {
            request = request.set("authorization", format!("Bearer {secret}"));
        }
        let answer = fetch(request).await?;
        match answer.is_ok() {
            true => Ok(()),
            false => Err(Error::internal(format!("it answered {}", answer.status))),
        }
    }
}

struct Waiting(Option<Message>);

impl Waiting {
    async fn end(mut self, outcome: Outcome) {
        if let Some(message) = self.0.take()
            && outcome != Outcome::RolledBack
        {
            message.send().await;
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(message) = self.0.take()
            && let Ok(runtime) = Handle::try_current()
        {
            runtime.spawn(message.send());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use cargohold_contracts::{
        Cms, CmsParts, Config, DatabaseAdapter, KvAdapter, Memory, Operations, RequestOptions,
        SanitizedConfig, TransactionId,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::mpsc,
    };

    use super::*;

    pub async fn request() -> Req {
        let config = Arc::new(SanitizedConfig {
            settings: Config::new("secret", Memory).settings,
            collections: Vec::new(),
            globals: Vec::new(),
            blocks: Vec::new(),
        });
        let db = DatabaseAdapter::connect(&Memory, config.clone())
            .await
            .unwrap();
        let kv = KvAdapter::connect(&Memory, db.clone()).await.unwrap();
        let cms = Cms::new(CmsParts {
            config,
            db,
            email: None,
            kv,
            operations: Operations::default(),
        });
        cms.request(RequestOptions::default())
    }

    async fn website() -> (String, mpsc::UnboundedReceiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/next", listener.local_addr().unwrap());
        let (sender, requests) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = String::new();
                while !request.as_str().contains('}') {
                    let mut part = [0; 1024];
                    let length = stream.read(&mut part).await.unwrap();
                    assert_ne!(length, 0);
                    request.push_str(&String::from_utf8_lossy(&part[..length]));
                }
                sender.send(request).unwrap();
                let answer = "HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        (url, requests)
    }

    #[tokio::test]
    async fn the_website_learns_of_a_change_when_it_is_saved() {
        let (url, mut requests) = website().await;
        let tell = |req: Option<&Req>, path: &str| {
            let message = Message {
                url: url.clone(),
                secret: Some("key".into()),
                change: json!({ "path": path }),
            };
            message.send_after(req);
        };
        let request = request().await;
        let id: TransactionId = "1".into();
        let mut req = request.with(|parts| parts.transaction = Some(id.clone()));

        tell(Some(&req), "/undone");
        req.cms.rollback_transaction(&id).await.unwrap();
        let id: TransactionId = "2".into();
        req = request.with(|parts| parts.transaction = Some(id.clone()));
        tell(Some(&req), "/saved");
        tokio::task::yield_now().await;
        assert!(requests.try_recv().is_err());
        req.cms.commit_transaction(&id).await.unwrap();
        let sent = requests.try_recv().unwrap();
        assert!(sent.starts_with("POST /next HTTP/1.1\r\n"));
        assert!(sent.contains("authorization: Bearer key\r\n"));
        assert!(sent.contains("content-type: application/json\r\n"));
        assert!(sent.ends_with(r#"{"path":"/saved"}"#));

        tell(None, "/background");
        assert!(requests.recv().await.unwrap().contains("/background"));
        tell(Some(&request), "/endpoint");
        drop((req, request));
        assert!(requests.recv().await.unwrap().contains("/endpoint"));
        assert!(requests.try_recv().is_err());
    }
}
