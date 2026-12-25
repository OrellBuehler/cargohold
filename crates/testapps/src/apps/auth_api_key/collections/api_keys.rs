use cargohold::{Auth, Collection, Labels, text};

pub fn api_keys() -> Collection {
    Collection::new("api-keys")
        .auth(Auth::new().disable_local_strategy(true).use_api_key(true))
        .field(text("name"))
        .labels(Labels::new("API Key", "API Keys"))
}
