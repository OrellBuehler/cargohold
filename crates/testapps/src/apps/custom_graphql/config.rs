use cargohold::{Config, TypescriptConfig};

// Not ported yet: graphQL.mutations, custom-graphql/config.ts:36
// Not ported yet: graphQL.queries, custom-graphql/config.ts:48
pub fn config(config: Config) -> Config {
    config.typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
