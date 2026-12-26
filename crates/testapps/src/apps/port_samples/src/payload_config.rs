use std::env;

use cargohold::{Config, postgres};

use crate::apps::port_samples::src::collections;

pub fn config(config: Config) -> Config {
    config
        .collections(collections::collections())
        .db(postgres(env::var("DATABASE_URL").unwrap_or_default()))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
}
