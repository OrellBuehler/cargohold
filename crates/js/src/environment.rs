use std::env;

pub fn node_env() -> String {
    let own = env::var("NODE_ENV").ok().filter(|mode| !mode.is_empty());
    own.unwrap_or_else(|| match cfg!(debug_assertions) {
        true => "development".into(),
        false => "production".into(),
    })
}
