use cargohold::{ApiKeys, Auth, Collection};

pub fn revealable_keys() -> Collection {
    Collection::new("revealableKeys").auth(
        Auth::new()
            .disable_local_strategy(true)
            .use_api_key(ApiKeys { reveal: true }),
    )
}
