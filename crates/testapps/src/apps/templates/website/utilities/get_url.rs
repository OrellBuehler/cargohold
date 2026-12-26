use std::env;

use cargohold::{Value, js::Js};

pub fn get_server_side_url() -> Option<Value> {
    env::var("NEXT_PUBLIC_SERVER_URL").ok().truthy_or(
        if env::var("VERCEL_PROJECT_PRODUCTION_URL").ok().is_truthy() {
            format!(
                "https://{}",
                env::var("VERCEL_PROJECT_PRODUCTION_URL").ok().to_text()
            )
        } else {
            "http://localhost:3000".to_string()
        },
    )
}
