use std::env;

use cargohold::{
    Outcome, Req, Value,
    js::{Fetch, Js, fetch, log},
    json,
};

fn send(req: &Req, change: Value) {
    let Ok(url) = env::var("REVALIDATE_URL") else {
        return;
    };
    req.after_transaction(move |outcome| async move {
        if outcome != Outcome::Saved {
            return;
        }
        let secret = env::var("REVALIDATE_SECRET").unwrap_or_default();
        let request = Fetch::new(&url)
            .method("POST")
            .set("authorization", format!("Bearer {secret}"))
            .set("content-type", "application/json")
            .body(change.to_string())
            .timeout(5000);
        match fetch(request).await {
            Ok(answer) if answer.is_ok() => {}
            Ok(answer) => log::error(format!("{url} answered {} to {change}", answer.status)),
            Err(error) => log::error(format!("{url} did not get {change}: {}", error.message)),
        }
    });
}

pub fn revalidate_path(req: &Req, path: impl Js) {
    send(req, json!({ "path": path.to_text() }));
}

pub fn revalidate_tag(req: &Req, tag: &str) {
    send(req, json!({ "tag": tag, "profile": "max" }));
}
