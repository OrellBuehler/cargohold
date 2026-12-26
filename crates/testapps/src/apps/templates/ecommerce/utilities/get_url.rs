use std::env;

use cargohold::{Value, js::Js};

pub fn get_server_side_url() -> Option<Value> {
    let mut url: Option<Value> = env::var("NEXT_PUBLIC_SERVER_URL").ok().to_json();
    if !url.is_truthy() && env::var("VERCEL_PROJECT_PRODUCTION_URL").ok().is_truthy() {
        return Some(Value::from(format!(
            "https://{}",
            env::var("VERCEL_PROJECT_PRODUCTION_URL").ok().to_text()
        )));
    }
    if !url.is_truthy() {
        url = Some(Value::from("http://localhost:3000"));
    }
    url
}
