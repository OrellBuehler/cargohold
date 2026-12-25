use cargohold::{Config, GraphqlConfig};

use crate::apps::admin_routing::collections::posts;

pub fn config(config: Config) -> Config {
    config
        .collection(posts::posts())
        .graphql(GraphqlConfig::new().disable_playground_in_production(false))
}
